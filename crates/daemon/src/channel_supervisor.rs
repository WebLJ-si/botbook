//! Explicitly enabled channel lifecycle. Stop signals are observed only between completed cycles.
//!
//! The caller must signal the watch receiver and await `run`; aborting/dropping this future is not
//! a graceful shutdown. In particular, the daemon lock must outlive all child joins and recovery.
use crate::telegram::{deliver_once, poll_once};
use botbook_channels::telegram::Telegram;
use botbook_core::{Error, Result, Uuid};
use botbook_store::{OrgStore, Store};
use std::{
    collections::{BTreeMap, BTreeSet},
    future::Future,
    time::Duration,
};
use tokio::{sync::watch, task::JoinHandle};

struct Group {
    stop: watch::Sender<bool>,
    poll: JoinHandle<Result<()>>,
    delivery: JoinHandle<Result<()>>,
    stopping: bool,
}

#[derive(Clone, Copy)]
enum WorkerKind {
    Poll,
    Delivery,
}

async fn database<T: Send + 'static>(
    store: Store,
    org: Uuid,
    operation: impl FnOnce(&mut OrgStore) -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(move || operation(&mut store.open(org)?))
        .await
        .map_err(|_| Error::Storage)?
}
fn requested(stop: &watch::Receiver<bool>) -> bool {
    *stop.borrow() || stop.has_changed().is_err()
}

/// Await an issued cycle without racing a stop future against it. This deliberately also awaits
/// any pending spawn_blocking mutation or HTTP finalization before yielding control to shutdown.
async fn complete_cycle<T>(
    stop: &watch::Receiver<bool>,
    cycle: impl Future<Output = T>,
) -> Option<T> {
    if requested(stop) {
        None
    } else {
        Some(cycle.await)
    }
}
async fn cooldown(stop: &mut watch::Receiver<bool>, duration: Duration) {
    if requested(stop) {
        return;
    }
    tokio::select! {
        _=tokio::time::sleep(duration)=>{},
        _=stop.changed()=>{},
    }
}
/// Ignores a failure which is retried anyway; only `Error::stops_server` is passed on.
fn tolerate<T>(result: Result<T>) -> Result<()> {
    match result {
        Err(error) if error.stops_server() => Err(error),
        _ => Ok(()),
    }
}

async fn worker(
    store: Store,
    org: Uuid,
    channel: Uuid,
    kind: WorkerKind,
    mut stop: watch::Receiver<bool>,
) -> Result<()> {
    let mut client = None;
    let mut unsettled = false;
    loop {
        let cycle = complete_cycle(&stop, async {
            // This worker is the only sender: after a failed cycle, a delivery still in flight is
            // one whose result was never stored. Mark it uncertain so an admin can resolve it.
            if unsettled {
                database(store.clone(), org, move |db| {
                    db.recover_telegram_channel(channel)
                })
                .await?;
                unsettled = false;
            }
            // No transport exists until an explicitly enabled channel with live attenuated
            // authority is loaded. Recheck before each complete cycle, including cached clients.
            let runtime =
                database(store.clone(), org, move |db| db.telegram_runtime(channel)).await?;
            if client.is_none() {
                client = Some(Telegram::enable(runtime.bot_token)?);
            }
            let client = client.as_ref().ok_or(Error::ChannelUnavailable)?;
            match kind {
                WorkerKind::Poll => {
                    poll_once(store.clone(), org, channel, client).await?;
                    Ok(true)
                }
                WorkerKind::Delivery => deliver_once(store.clone(), org, channel, client).await,
            }
        })
        .await;
        let Some(cycle) = cycle else { return Ok(()) };
        let delay = match cycle {
            Ok(worked) => {
                // An idle delivery check must not erase a concurrent poll error. Actual
                // successful operations may clear the generic last-operation status.
                if worked {
                    tolerate(
                        database(store.clone(), org, move |db| {
                            db.record_telegram_error(channel, None)
                        })
                        .await,
                    )?;
                }
                match kind {
                    WorkerKind::Delivery if worked => Duration::from_secs(1),
                    _ => Duration::from_millis(200),
                }
            }
            Err(error) => {
                let diagnostic_error = error.clone();
                let diagnostics = store.diagnostics();
                let _ = tokio::task::spawn_blocking(move || {
                    diagnostics.record(
                        botbook_core::diagnostics::DiagnosticKind::ChannelFailure,
                        botbook_core::diagnostics::Severity::Error,
                        Some(&diagnostic_error),
                        Some(org),
                        None,
                    )
                })
                .await;
                if error.stops_server() {
                    return Err(error);
                }
                unsettled = matches!(kind, WorkerKind::Delivery);
                let delay = if matches!(error, Error::RateLimited) {
                    Duration::from_secs(60)
                } else {
                    Duration::from_secs(30)
                };
                tolerate(
                    database(store.clone(), org, move |db| {
                        db.record_telegram_error(channel, Some(&error))
                    })
                    .await,
                )?;
                delay
            }
        };
        cooldown(&mut stop, delay).await;
    }
}

fn start_group(store: Store, org: Uuid, channel: Uuid) -> Group {
    let (stop, receiver) = watch::channel(false);
    let poll = tokio::spawn(worker(
        store.clone(),
        org,
        channel,
        WorkerKind::Poll,
        receiver.clone(),
    ));
    let delivery = tokio::spawn(worker(store, org, channel, WorkerKind::Delivery, receiver));
    Group {
        stop,
        poll,
        delivery,
        stopping: false,
    }
}

/// Joins the groups and recovers their channels. Returns the channels whose recovery failed for a
/// passing reason and has to be repeated before they may start again.
async fn stop_groups(
    groups: BTreeMap<Uuid, Group>,
    store: Store,
    org: Uuid,
) -> Result<BTreeSet<Uuid>> {
    // Signal everybody first; do not make a later group keep issuing work while awaiting an earlier one.
    for group in groups.values() {
        let _ = group.stop.send(true);
    }
    let mut failed = false;
    let mut unrecovered = BTreeSet::new();
    for (channel, group) in groups {
        // Await BOTH even if the first result reports a panic/error. Never detach its sibling.
        let poll = group.poll.await;
        let delivery = group.delivery.await;
        if !matches!(poll, Ok(Ok(()))) || !matches!(delivery, Ok(Ok(()))) {
            failed = true;
        }
        // Recovery is permitted only after every old request/claim/finalization for this channel
        // has conclusively stopped. Disabled groups cannot race new groups for the same ID.
        match recover(store.clone(), org, channel).await {
            Ok(true) => {}
            Ok(false) => {
                unrecovered.insert(channel);
            }
            Err(_) => failed = true,
        }
    }
    if failed {
        Err(Error::Storage)
    } else {
        Ok(unrecovered)
    }
}

/// `Ok(false)` means try again later. A channel which no longer exists needs no recovery.
async fn recover(store: Store, org: Uuid, channel: Uuid) -> Result<bool> {
    match database(store, org, move |db| db.recover_telegram_channel(channel)).await {
        Ok(_) | Err(Error::NotFound) => Ok(true),
        Err(error) if error.stops_server() => Err(error),
        Err(_) => Ok(false),
    }
}

/// Reconcile at most eight explicitly enabled channels until cooperatively stopped.
/// Startup inflight recovery must be completed by the daemon before calling this supervisor.
pub async fn run(store: Store, org: Uuid, mut stop: watch::Receiver<bool>) -> Result<()> {
    let mut groups = BTreeMap::<Uuid, Group>::new();
    let mut unrecovered = BTreeSet::<Uuid>::new();
    let mut failed = false;
    loop {
        if requested(&stop) {
            break;
        }
        // An active worker has no normal exit until signalled. Panics and unexpected returns
        // stop its siblings/all groups before surfacing a stable fatal error to the daemon.
        if groups.values().any(|group| {
            !group.stopping && (group.poll.is_finished() || group.delivery.is_finished())
        }) {
            failed = true;
            break;
        }
        let enabled = match database(store.clone(), org, |db| db.enabled_telegram_channels()).await
        {
            Ok(enabled) if enabled.len() <= 8 => enabled.into_iter().collect::<BTreeSet<_>>(),
            Err(error) if !error.stops_server() => {
                crate::report_cycle_failure(&store, org, "channels", &error);
                cooldown(&mut stop, crate::RETRY_DELAY).await;
                continue;
            }
            _ => {
                failed = true;
                break;
            }
        };
        if requested(&stop) {
            break;
        }
        for (id, group) in &mut groups {
            if !enabled.contains(id) && !group.stopping {
                let _ = group.stop.send(true);
                group.stopping = true;
            }
        }
        // Reconciliation remains responsive while issued cycles finish. Only join completed
        // stopped groups here; a global stop below joins every remaining group without cancellation.
        let finished = groups
            .iter()
            .filter_map(|(id, group)| {
                (group.stopping && group.poll.is_finished() && group.delivery.is_finished())
                    .then_some(*id)
            })
            .collect::<Vec<_>>();
        for id in finished {
            if let Some(group) = groups.remove(&id) {
                match stop_groups(BTreeMap::from([(id, group)]), store.clone(), org).await {
                    Ok(left) => unrecovered.extend(left),
                    Err(_) => {
                        failed = true;
                        break;
                    }
                }
            }
        }
        for id in unrecovered.clone() {
            match recover(store.clone(), org, id).await {
                Ok(true) => {
                    unrecovered.remove(&id);
                }
                Ok(false) => {}
                Err(_) => failed = true,
            }
        }
        if failed {
            break;
        }
        for id in enabled.difference(&unrecovered).copied() {
            // A rapid disable/re-enable cannot start new work before the old group was joined/recovered.
            groups
                .entry(id)
                .or_insert_with(|| start_group(store.clone(), org, id));
        }
        tokio::select! {
            _=tokio::time::sleep(Duration::from_secs(1))=>{},
            _=stop.changed()=>{},
        }
    }
    // Anything left unrecovered is recovered by the daemon at its next start.
    let cleanup = stop_groups(groups, store, org).await.map(|_| ());
    if failed { Err(Error::Storage) } else { cleanup }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };

    #[tokio::test]
    async fn cooperative_stop_waits_for_issued_blocking_mutation_and_finalization() {
        let (stop, receiver) = watch::channel(false);
        let started = Arc::new(tokio::sync::Notify::new());
        let worker_started = started.clone();
        let committed = Arc::new(AtomicBool::new(false));
        let worker_committed = committed.clone();
        let finalized = Arc::new(AtomicBool::new(false));
        let worker_finalized = finalized.clone();
        let (release, wait) = std::sync::mpsc::channel();
        let handle = tokio::spawn(async move {
            complete_cycle(&receiver, async move {
                tokio::task::spawn_blocking(move || {
                    worker_started.notify_one();
                    wait.recv().map_err(|_| Error::Storage)?;
                    worker_committed.store(true, Ordering::SeqCst);
                    Ok::<(), Error>(())
                })
                .await
                .map_err(|_| Error::Storage)??;
                worker_finalized.store(true, Ordering::SeqCst);
                Ok::<(), Error>(())
            })
            .await
        });
        tokio::time::timeout(Duration::from_secs(5), started.notified())
            .await
            .unwrap();
        stop.send(true).unwrap();
        tokio::task::yield_now().await;
        assert!(!handle.is_finished());
        assert!(!committed.load(Ordering::SeqCst));
        assert!(!finalized.load(Ordering::SeqCst));
        release.send(()).unwrap();
        assert!(matches!(handle.await.unwrap(), Some(Ok(()))));
        assert!(committed.load(Ordering::SeqCst));
        assert!(finalized.load(Ordering::SeqCst));
    }
    #[tokio::test]
    async fn a_store_error_does_not_end_the_supervisor() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (stop, receiver) = watch::channel(false);
        // No such organization: every cycle fails in the store.
        let supervisor = tokio::spawn(run(store, Uuid::new_v4(), receiver));
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!supervisor.is_finished());
        stop.send(true).unwrap();
        supervisor.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn a_deleted_channel_is_stopped_without_failing_the_supervisor() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (org, _) = store
            .bootstrap(
                "Test",
                "owner",
                &botbook_core::Secret::new("owner test password".into()),
            )
            .unwrap();
        let (stop, _receiver) = watch::channel(false);
        let group = Group {
            stop,
            poll: tokio::spawn(async { Ok(()) }),
            delivery: tokio::spawn(async { Ok(()) }),
            stopping: true,
        };
        // A fresh start removes channels while their workers are still registered.
        let left = stop_groups(BTreeMap::from([(Uuid::new_v4(), group)]), store, org)
            .await
            .unwrap();
        assert!(left.is_empty());
    }

    #[tokio::test]
    async fn already_stopped_cycle_is_never_issued() {
        let (stop, receiver) = watch::channel(false);
        stop.send(true).unwrap();
        let called = Arc::new(AtomicBool::new(false));
        let marker = called.clone();
        let result = complete_cycle(&receiver, async move {
            marker.store(true, Ordering::SeqCst);
        })
        .await;
        assert!(result.is_none());
        assert!(!called.load(Ordering::SeqCst));
    }
}
