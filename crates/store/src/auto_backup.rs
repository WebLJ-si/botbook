//! Weekly automatic online backups, kept apart from the ones a person creates.
use super::*;

/// Name prefix which marks a backup as automatic; only these are ever rotated away.
pub const AUTO_BACKUP_PREFIX: &str = "backup-auto-";
pub const AUTO_BACKUP_INTERVAL_MS: u128 = 7 * 24 * 60 * 60 * 1000;
pub const AUTO_BACKUPS_KEPT: usize = 8;

impl OrgStore {
    /// Creates a backup in `dir` when the newest automatic one is a week old or missing, then
    /// removes the oldest automatic ones beyond the retention. Returns the new file name.
    pub fn weekly_backup(&mut self, dir: &Path, now_ms: u128) -> Result<Option<String>> {
        fs::create_dir_all(dir).map_err(storage)?;
        let mut existing = automatic_backups(dir)?;
        if let Some((newest, _)) = existing.last()
            && now_ms.saturating_sub(*newest) < AUTO_BACKUP_INTERVAL_MS
        {
            return Ok(None);
        }
        let filename = format!("{AUTO_BACKUP_PREFIX}{now_ms}.sqlite");
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        audit(&tx, "daemon", "store.backup_created", &filename)?;
        tx.commit().map_err(storage)?;
        self.backup(&dir.join(&filename))?;
        existing.push((now_ms, dir.join(&filename)));
        let surplus = existing.len().saturating_sub(AUTO_BACKUPS_KEPT);
        for (_, old) in existing.into_iter().take(surplus) {
            fs::remove_file(old).map_err(storage)?;
        }
        Ok(Some(filename))
    }
}

/// Automatic backups in `dir`, oldest first.
fn automatic_backups(dir: &Path) -> Result<Vec<(u128, std::path::PathBuf)>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).map_err(storage)? {
        let entry = entry.map_err(storage)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(stamp) = name
            .strip_prefix(AUTO_BACKUP_PREFIX)
            .and_then(|rest| rest.strip_suffix(".sqlite"))
            .and_then(|stamp| stamp.parse::<u128>().ok())
        {
            found.push((stamp, entry.path()));
        }
    }
    found.sort();
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_backup_leaves_no_file_behind() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, _) = store
            .bootstrap("Broken", "owner", &Secret::new("backup test pass".into()))
            .unwrap();
        let org = store.open(org).unwrap();
        // The copy fails its integrity check on this row.
        org.conn
            .execute_batch("PRAGMA ignore_check_constraints=1; CREATE TABLE broken(v INTEGER CHECK(v>0)); INSERT INTO broken VALUES(0);")
            .unwrap();
        let backups = dir.path().join("backups");
        std::fs::create_dir(&backups).unwrap();
        assert!(org.backup(&backups.join("backup-1.sqlite")).is_err());
        assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 0);
    }

    #[test]
    fn backs_up_weekly_and_rotates_only_automatic_files() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, _) = store
            .bootstrap("Auto", "owner", &Secret::new("backup test pass".into()))
            .unwrap();
        let mut org = store.open(org).unwrap();
        let backups = dir.path().join("backups");
        fs::create_dir_all(&backups).unwrap();
        fs::write(backups.join("backup-1.sqlite"), b"made by a person").unwrap();

        let week = AUTO_BACKUP_INTERVAL_MS;
        let first = org.weekly_backup(&backups, week).unwrap().unwrap();
        assert!(org.weekly_backup(&backups, 2 * week - 1).unwrap().is_none());
        for n in 2..=AUTO_BACKUPS_KEPT as u128 + 1 {
            assert!(org.weekly_backup(&backups, n * week).unwrap().is_some());
        }
        assert_eq!(
            automatic_backups(&backups).unwrap().len(),
            AUTO_BACKUPS_KEPT
        );
        assert!(!backups.join(first).exists());
        assert!(backups.join("backup-1.sqlite").exists());
        assert!(org.verify_audit().is_ok());
    }
}
