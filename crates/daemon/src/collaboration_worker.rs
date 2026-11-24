//! Organization-local automatic collaboration with bounded transactional dispatch.
//!
//! Policy and live authority are rechecked by the store on every cycle. The worker never calls a
//! provider or another organization; generated work uses the ordinary task queue and profile rules.
//! Shutdown must signal `stop` and join `run`: issued database mutations are never detached.
use botbook_core::{Error, Result, Uuid};
use botbook_store::Store;
use std::{future::Future, time::Duration};
use tokio::sync::watch;

const POLL_INTERVAL: Duration = Duration::from_secs(1);

fn requested(stop: &watch::Receiver<bool>) -> bool {
    *stop.borrow() || stop.has_changed().is_err()
}

async fn run_dispatch<F, C>(mut stop: watch::Receiver<bool>, mut dispatch: F) -> Result<()>
where
    F: FnMut(watch::Receiver<bool>) -> C,
    C: Future<Output = Result<usize>>,
{
    while !requested(&stop) {
        // Do not select against this future: a database transaction already issued must finish
        // before the daemon can release its exclusive lifecycle lock, even after stop is signalled.
        dispatch(stop.clone()).await?;
        if requested(&stop) {
            break;
        }
        tokio::select! {
            _ = tokio::time::sleep(POLL_INTERVAL) => {},
            _ = stop.changed() => {},
        }
    }
    Ok(())
}

/// Dispatch at most the store's per-cycle limit, only after explicit local policy activation.
/// Unknown provider quota is reported honestly; the store requires explicit limited consent for
/// paid work in that case. Mock profiles remain deterministic.
/// A storage/policy error exits the worker for the daemon's cooperative fatal supervision.
pub async fn run(store: Store, org: Uuid, stop: watch::Receiver<bool>) -> Result<()> {
    run_dispatch(stop, move |stop| {
        let store = store.clone();
        async move {
            tokio::task::spawn_blocking(move || {
                // A queued blocking job may start after shutdown. Do not issue new work then.
                if requested(&stop) {
                    return Ok(0);
                }
                let mut database = store.open(org)?;
                if requested(&stop) {
                    return Ok(0);
                }
                // CLI token counts do not establish remaining subscription quota. Never invent a
                // percentage or use another profile's allowance to authorize paid background work.
                database.dispatch_collaboration(None)
            })
            .await
            .map_err(|_| Error::Storage)?
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };

    #[tokio::test]
    async fn stopped_or_closed_worker_never_dispatches() {
        for closed in [false, true] {
            let (stop, receiver) = watch::channel(false);
            if closed {
                drop(stop);
            } else {
                stop.send(true).unwrap();
            }
            let calls = AtomicUsize::new(0);
            run_dispatch(receiver, |_| async {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(0)
            })
            .await
            .unwrap();
            assert_eq!(calls.load(Ordering::SeqCst), 0);
        }
    }

    #[tokio::test]
    async fn shutdown_waits_for_issued_mutation_then_issues_nothing_else() {
        let (stop, receiver) = watch::channel(false);
        let (release, waiting) = std::sync::mpsc::channel();
        let mut waiting = Some(waiting);
        let started = Arc::new(tokio::sync::Notify::new());
        let committed = Arc::new(AtomicBool::new(false));
        let marker = committed.clone();
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let began = started.clone();
        let worker = tokio::spawn(async move {
            run_dispatch(receiver, move |_| {
                count.fetch_add(1, Ordering::SeqCst);
                let waiting = waiting.take().unwrap();
                let marker = marker.clone();
                let began = began.clone();
                async move {
                    tokio::task::spawn_blocking(move || {
                        began.notify_one();
                        waiting
                            .recv_timeout(Duration::from_secs(5))
                            .map_err(|_| Error::Storage)?;
                        marker.store(true, Ordering::SeqCst);
                        Ok(1)
                    })
                    .await
                    .map_err(|_| Error::Storage)?
                }
            })
            .await
        });
        tokio::time::timeout(Duration::from_secs(5), started.notified())
            .await
            .unwrap();
        stop.send(true).unwrap();
        tokio::task::yield_now().await;
        assert!(!worker.is_finished());
        assert!(!committed.load(Ordering::SeqCst));
        release.send(()).unwrap();
        worker.await.unwrap().unwrap();
        assert!(committed.load(Ordering::SeqCst));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn dispatch_error_is_fatal_without_retry() {
        let (_stop, receiver) = watch::channel(false);
        let calls = AtomicUsize::new(0);
        let outcome = run_dispatch(receiver, |_| async {
            calls.fetch_add(1, Ordering::SeqCst);
            Err(Error::Storage)
        })
        .await;
        assert!(matches!(outcome, Err(Error::Storage)));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}
