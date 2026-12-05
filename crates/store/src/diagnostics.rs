//! Separate, bounded, best-effort journal so a failed organization transaction can still be diagnosed.
use super::{Store, now, private_dir, storage, uuid};
use botbook_core::{Error, Principal, Result, Role, Uuid, diagnostics::*};
use rusqlite::{Connection, params};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

pub const MAX_EVENTS: usize = 10_000;
pub const RETENTION_DAYS: u16 = 14;

#[derive(Debug, Clone)]
pub struct Diagnostics {
    root: PathBuf,
    dropped: Arc<AtomicU64>,
}
impl Diagnostics {
    pub(crate) fn new(root: PathBuf) -> Self {
        Self {
            root,
            dropped: Arc::new(AtomicU64::new(0)),
        }
    }
    fn connection(&self) -> Result<Connection> {
        let folder = self.root.join("diagnostics");
        private_dir(&folder)?;
        let path = folder.join("events.sqlite");
        for name in ["events.sqlite", "events.sqlite-wal", "events.sqlite-shm"] {
            if let Ok(meta) = std::fs::symlink_metadata(folder.join(name))
                && !meta.file_type().is_file()
            {
                return Err(Error::Storage);
            }
        }
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&path) {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(Error::Storage),
        }
        let mut conn = Connection::open(path).map_err(storage)?;
        conn.busy_timeout(Duration::from_millis(50))
            .map_err(storage)?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(storage)?;
        conn.pragma_update(None, "max_page_count", 8192)
            .map_err(storage)?;
        conn.pragma_update(None, "journal_size_limit", 1048576)
            .map_err(storage)?;
        conn.pragma_update(None, "wal_autocheckpoint", 100)
            .map_err(storage)?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        let version: i64 = tx
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(storage)?;
        if version == 0 {
            tx.execute_batch(include_str!("../migrations/diagnostics-001.sql"))
                .map_err(storage)?;
            tx.execute(
                "INSERT INTO metadata VALUES(?1)",
                [Uuid::new_v4().to_string()],
            )
            .map_err(storage)?;
        } else if version != 1 {
            return Err(Error::Storage);
        }
        tx.commit().map_err(storage)?;
        Ok(conn)
    }
    pub fn node_id(&self) -> Result<Uuid> {
        uuid(
            self.connection()?
                .query_row("SELECT node_id FROM metadata", [], |r| r.get(0))
                .map_err(storage)?,
        )
    }
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
    pub fn mark_dropped(&self) {
        if self.dropped.fetch_add(1, Ordering::Relaxed) == 0 {
            eprintln!("{{\"kind\":\"diagnostics_unavailable\",\"details\":\"redacted\"}}");
        }
    }
    pub fn record(
        &self,
        kind: DiagnosticKind,
        severity: Severity,
        error: Option<&Error>,
        org: Option<Uuid>,
        task: Option<Uuid>,
    ) {
        let result = (|| {
            let event = DiagnosticEvent {
                id: Uuid::new_v4(),
                node_id: self.node_id()?,
                occurred_at: now()?,
                kind,
                severity,
                error: error.map(Into::into),
                organization_id: org,
                task_id: task,
                request_id: None,
                route: None,
                method: None,
                status: None,
                duration_ms: None,
            };
            self.append(&[event], false).map(|_| ())
        })();
        if result.is_err() {
            self.mark_dropped();
        }
    }
    pub fn append(&self, events: &[DiagnosticEvent], remote: bool) -> Result<usize> {
        if events.len() > 100 {
            return Err(Error::InvalidInput);
        }
        let mut conn = self.connection()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        let received = now()?;
        let mut inserted = 0;
        for event in events {
            if event.occurred_at < 0 || event.status.is_some_and(|s| !(100..=599).contains(&s)) {
                return Err(Error::InvalidInput);
            }
            let payload = serde_json::to_string(event).map_err(storage)?;
            let severity = match event.severity {
                Severity::Info => "info",
                Severity::Warning => "warning",
                Severity::Error => "error",
            };
            inserted+=tx.execute("INSERT INTO diagnostics(id,node_id,received_at,remote,severity,payload) VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(node_id,id) DO NOTHING",params![event.id.to_string(),event.node_id.to_string(),received,remote,severity,payload]).map_err(storage)?;
        }
        // Local and received events are bounded separately, so a sender never pushes out this
        // node's own journal. Warnings cannot evict every error during an authentication flood.
        tx.execute("DELETE FROM diagnostics WHERE severity!='error' AND sequence IN(SELECT sequence FROM diagnostics WHERE severity!='error' AND remote=?1 ORDER BY sequence DESC LIMIT -1 OFFSET 2000)",[remote]).map_err(storage)?;
        tx.execute("DELETE FROM diagnostics WHERE received_at<?1 OR sequence IN(SELECT sequence FROM diagnostics WHERE remote=?3 ORDER BY sequence DESC LIMIT -1 OFFSET ?2)",params![received-86400*i64::from(RETENTION_DAYS),MAX_EVENTS as i64,remote]).map_err(storage)?;
        tx.commit().map_err(storage)?;
        Ok(inserted)
    }
    pub fn page(&self, before: Option<i64>, limit: u16) -> Result<DiagnosticPage> {
        self.page_filtered(before, limit, None, None, None)
    }
    pub fn page_filtered(
        &self,
        before: Option<i64>,
        limit: u16,
        node: Option<Uuid>,
        kind: Option<DiagnosticKind>,
        severity: Option<Severity>,
    ) -> Result<DiagnosticPage> {
        if before.is_some_and(|v| v <= 0) || !(1..=100).contains(&limit) {
            return Err(Error::InvalidInput);
        }
        let conn = self.connection()?;
        let mut stmt=conn.prepare("SELECT sequence,received_at,remote,payload FROM diagnostics WHERE sequence<?1 AND received_at>=?3 AND (?4 IS NULL OR node_id=?4) AND (?5 IS NULL OR json_extract(payload,'$.kind')=?5) AND (?6 IS NULL OR severity=?6) ORDER BY sequence DESC LIMIT ?2").map_err(storage)?;
        let kind = kind
            .map(|k| serde_json::to_value(k).map_err(storage))
            .transpose()?
            .and_then(|v| v.as_str().map(str::to_owned));
        let severity = severity
            .map(|k| serde_json::to_value(k).map_err(storage))
            .transpose()?
            .and_then(|v| v.as_str().map(str::to_owned));
        let mut rows = stmt
            .query(params![
                before.unwrap_or(i64::MAX),
                i64::from(limit) + 1,
                now()? - 86400 * i64::from(RETENTION_DAYS),
                node.map(|v| v.to_string()),
                kind,
                severity
            ])
            .map_err(storage)?;
        let mut events = Vec::new();
        while let Some(row) = rows.next().map_err(storage)? {
            let payload: String = row.get(3).map_err(storage)?;
            let event: DiagnosticEvent = serde_json::from_str(&payload).map_err(storage)?;
            let received_at: i64 = row.get(1).map_err(storage)?;
            events.push(DiagnosticRow {
                sequence: row.get(0).map_err(storage)?,
                received_at,
                remote: row.get(2).map_err(storage)?,
                clock_skew: received_at.abs_diff(event.occurred_at) > 300,
                event,
            });
        }
        let next_before = if events.len() > usize::from(limit) {
            events.pop();
            events.last().map(|e| e.sequence)
        } else {
            None
        };
        let retained_events = usize::try_from(
            conn.query_row("SELECT COUNT(*) FROM diagnostics", [], |r| {
                r.get::<_, i64>(0)
            })
            .map_err(storage)?,
        )
        .map_err(storage)?;
        Ok(DiagnosticPage {
            node_id: self.node_id()?,
            events,
            next_before,
            retained_events,
            dropped_since_start: self.dropped(),
            retention_days: RETENTION_DAYS,
            max_events: 2 * MAX_EVENTS,
        })
    }
    /// Locally emitted events only; received events are never forwarded again.
    pub fn outgoing(&self, after: i64) -> Result<(Vec<DiagnosticEvent>, i64)> {
        let conn = self.connection()?;
        let mut stmt=conn.prepare("SELECT sequence,payload FROM diagnostics WHERE remote=0 AND sequence>?1 AND received_at>=?2 ORDER BY sequence LIMIT 50").map_err(storage)?;
        let rows = stmt
            .query_map(
                params![after, now()? - 86400 * i64::from(RETENTION_DAYS)],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
            )
            .map_err(storage)?;
        let mut events = Vec::new();
        let mut cursor = after;
        for row in rows {
            let (seq, payload) = row.map_err(storage)?;
            events.push(serde_json::from_str(&payload).map_err(storage)?);
            cursor = seq;
        }
        Ok((events, cursor))
    }
}
impl Store {
    pub fn diagnostics(&self) -> Diagnostics {
        self.diagnostics.clone()
    }
    pub fn require_server_owner(&self, org: Uuid, actor: &Principal) -> Result<()> {
        actor.admin()?;
        if actor.role != Role::Owner {
            return Err(Error::Forbidden);
        }
        let db = self.open(org)?;
        let tx = db.conn.unchecked_transaction().map_err(storage)?;
        super::validate_actor(&tx, actor)?;
        let primary: Uuid = serde_json::from_slice(
            &std::fs::read(self.root.join("organization.json")).map_err(storage)?,
        )
        .map_err(storage)?;
        if primary != org {
            return Err(Error::Forbidden);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn journal_survives_reopen_deduplicates_pages_and_never_reforwards_received_events() {
        let (dir, store, _, _) = crate::tests::fixture();
        let log = store.diagnostics();
        let node = log.node_id().unwrap();
        for _ in 0..105 {
            log.record(
                DiagnosticKind::TaskFailure,
                Severity::Error,
                Some(&Error::DriverUnavailable),
                None,
                None,
            );
        }
        let first = log.page(None, 50).unwrap();
        let second = log.page(first.next_before, 100).unwrap();
        assert_eq!(first.events.len(), 50);
        assert_eq!(second.events.len(), 55);
        assert!(
            first
                .events
                .iter()
                .all(|e| e.sequence > second.events[0].sequence)
        );
        let batch = vec![first.events[0].event.clone()];
        assert_eq!(log.append(&batch, false).unwrap(), 0);
        let mut remote = batch[0].clone();
        remote.id = Uuid::new_v4();
        remote.node_id = Uuid::new_v4();
        assert_eq!(log.append(&[remote], true).unwrap(), 1);
        let reopened = Store::new(dir.path()).unwrap().diagnostics();
        assert_eq!(reopened.node_id().unwrap(), node);
        assert_eq!(reopened.page(None, 100).unwrap().retained_events, 106);
        assert!(
            reopened
                .outgoing(0)
                .unwrap()
                .0
                .iter()
                .all(|e| e.node_id == node)
        );
        for (before, limit) in [(Some(0), 50), (None, 0), (None, 101)] {
            assert!(matches!(log.page(before, limit), Err(Error::InvalidInput)));
        }
    }
    #[test]
    fn bounded_retention_preserves_errors_during_warning_flood_and_reports_storage_contention() {
        let (_dir, store, _, _) = crate::tests::fixture();
        let log = store.diagnostics();
        log.record(
            DiagnosticKind::TaskFailure,
            Severity::Error,
            None,
            None,
            None,
        );
        let template = log.page(None, 1).unwrap().events.remove(0).event;
        for _ in 0..201 {
            let batch = (0..50)
                .map(|_| {
                    let mut e = template.clone();
                    e.id = Uuid::new_v4();
                    e.severity = Severity::Warning;
                    e
                })
                .collect::<Vec<_>>();
            log.append(&batch, false).unwrap();
        }
        assert_eq!(log.page(None, 1).unwrap().retained_events, 2001);
        let conn = log.connection().unwrap();
        conn.execute_batch("BEGIN IMMEDIATE").unwrap();
        let start = std::time::Instant::now();
        log.record(
            DiagnosticKind::DaemonFailure,
            Severity::Error,
            None,
            None,
            None,
        );
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(log.dropped() > 0);
        conn.execute_batch("ROLLBACK").unwrap();
    }
    #[test]
    fn received_events_never_evict_the_local_journal() {
        let (_dir, store, _, _) = crate::tests::fixture();
        let log = store.diagnostics();
        log.record(
            DiagnosticKind::TaskFailure,
            Severity::Error,
            None,
            None,
            None,
        );
        let template = log.page(None, 1).unwrap().events.remove(0).event;
        for _ in 0..=MAX_EVENTS / 100 {
            let batch = (0..100)
                .map(|_| {
                    let mut e = template.clone();
                    e.id = Uuid::new_v4();
                    e.node_id = Uuid::nil();
                    e
                })
                .collect::<Vec<_>>();
            log.append(&batch, true).unwrap();
        }
        assert_eq!(log.page(None, 1).unwrap().retained_events, MAX_EVENTS + 1);
        assert_eq!(log.outgoing(0).unwrap().0.len(), 1);
    }
    #[cfg(unix)]
    #[test]
    fn unsafe_diagnostic_path_fails_without_breaking_organization_data() {
        let (dir, store, org, token) = crate::tests::fixture();
        let outside = dir.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, dir.path().join("diagnostics")).unwrap();
        store.diagnostics().record(
            DiagnosticKind::DaemonFailure,
            Severity::Error,
            None,
            None,
            None,
        );
        assert_eq!(store.diagnostics().dropped(), 1);
        assert!(std::fs::read_dir(outside).unwrap().next().is_none());
        assert!(store.open(org).unwrap().authenticate(&token).is_ok());
    }
}
