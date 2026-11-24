//! Opt-in forwarding of local metadata only. At-least-once retries are safe for retained event IDs.
use botbook_core::{
    Error, Result, Uuid,
    diagnostics::{DiagnosticBatch, DiagnosticKind, Severity},
};
use botbook_store::Store;
use std::time::Duration;
use tokio::sync::watch;

async fn cycle(store: Store, org: Uuid, heartbeat: bool) -> Result<()> {
    let acknowledge_store = store.clone();
    let data = tokio::task::spawn_blocking(move || {
        let db = store.open(org)?;
        let Some(target) = db.diagnostic_forwarding(org)? else {
            return Ok(None);
        };
        let diagnostics = store.diagnostics();
        if heartbeat {
            diagnostics.record(
                DiagnosticKind::Heartbeat,
                Severity::Info,
                None,
                Some(org),
                None,
            );
        }
        let (events, cursor) = diagnostics.outgoing(target.acknowledged_sequence)?;
        if events.is_empty() {
            return Ok(None);
        }
        Ok::<_, Error>(Some((
            target,
            DiagnosticBatch {
                id: Uuid::new_v4(),
                source_node_id: diagnostics.node_id()?,
                source_organization_id: org,
                events,
            },
            cursor,
        )))
    })
    .await
    .map_err(|_| Error::Storage)??;
    let Some((target, batch, cursor)) = data else {
        return Ok(());
    };
    let client = botbook_channels::diagnostics::DiagnosticCollector::new(
        &target.origin,
        target.collector_node_id,
        target.credential,
        target.ca_pem.as_deref().map(str::as_bytes),
    )?;
    client.send(&batch).await?;
    // A configuration change during HTTP delivery cannot acknowledge a different target's queue.
    let revision = target.revision;
    // The caller joins this issued operation on shutdown.
    tokio::task::spawn_blocking(move || {
        acknowledge_store
            .open(org)?
            .acknowledge_diagnostics(revision, cursor)
    })
    .await
    .map_err(|_| Error::Storage)?
}
pub async fn run(store: Store, org: Uuid, mut stop: watch::Receiver<bool>) -> Result<()> {
    let mut last_heartbeat = std::time::Instant::now();
    while !*stop.borrow() && !stop.has_changed().is_err() {
        let heartbeat = last_heartbeat.elapsed() >= Duration::from_secs(30);
        if heartbeat {
            last_heartbeat = std::time::Instant::now();
        }
        let result = cycle(store.clone(), org, heartbeat).await;
        let delay = if let Err(error) = result {
            let diagnostics = store.diagnostics();
            let _ = tokio::task::spawn_blocking(move || {
                diagnostics.record(
                    DiagnosticKind::ForwardingFailure,
                    Severity::Warning,
                    Some(&error),
                    Some(org),
                    None,
                )
            })
            .await;
            Duration::from_secs(30)
        } else {
            Duration::from_secs(2)
        };
        if *stop.borrow() || stop.has_changed().is_err() {
            break;
        }
        tokio::select! {_=tokio::time::sleep(delay)=>{},_=stop.changed()=>{}}
    }
    Ok(())
}
