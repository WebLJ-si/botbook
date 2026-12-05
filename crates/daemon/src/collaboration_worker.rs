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
        let pause = match dispatch(stop.clone()).await {
            Ok(_) => POLL_INTERVAL,
            Err(error) if error.stops_server() => return Err(error),
            Err(_) => crate::RETRY_DELAY,
        };
        if requested(&stop) {
            break;
        }
        tokio::select! {
            _ = tokio::time::sleep(pause) => {},
            _ = stop.changed() => {},
        }
    }
    Ok(())
}

/// Dispatch at most the store's per-cycle limit, only after explicit local policy activation.
/// Unknown provider quota is reported honestly; the store requires explicit limited consent for
/// paid work in that case. Mock profiles remain deterministic.
/// Only an error which `stops_server` exits the worker; other failures are logged and retried.
pub async fn run(store: Store, org: Uuid, stop: watch::Receiver<bool>) -> Result<()> {
    run_dispatch(stop, move |stop| {
        let store = store.clone();
        async move {
            let log_store = store.clone();
            let outcome = tokio::task::spawn_blocking(move || {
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
                database.dispatch_due_scheduled_agent_tasks()?;
                database.dispatch_collaboration(None)
            })
            .await
            .map_err(|_| Error::Storage)?;
            if let Err(error) = &outcome
                && !error.stops_server()
            {
                crate::report_cycle_failure(&log_store, org, "collaboration", error);
            }
            outcome
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{CreateScheduledAgentTask, Secret, SetScheduledAgentTaskEnabled};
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
    async fn scheduled_task_worker_dispatches_due_schedules() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (organization, owner_token) = store
            .bootstrap(
                "Schedule worker",
                "owner",
                &Secret::new("schedule worker password".into()),
            )
            .unwrap();
        let mut database = store.open(organization).unwrap();
        let actor = database.authenticate(&owner_token).unwrap();
        let agent = database.agents(&actor).unwrap()[0].clone();
        let room = database.collaboration_rooms(&actor).unwrap()[0].id;
        let schedule = database
            .create_scheduled_agent_task(
                &actor,
                &CreateScheduledAgentTask {
                    room_id: room,
                    agent_id: agent.id,
                    profile_id: agent.profile_id,
                    prompt: "worker scheduled task".into(),
                    interval_seconds: 60,
                    max_runs_per_hour: 1,
                    allow_unknown_budget: false,
                },
            )
            .unwrap();
        assert!(!schedule.enabled);
        database
            .set_scheduled_agent_task_enabled(
                &actor,
                schedule.id,
                SetScheduledAgentTaskEnabled {
                    enabled: true,
                    expected_revision: 0,
                    allow_unknown_budget: None,
                },
            )
            .unwrap();
        drop(database);

        let (stop, receiver) = watch::channel(false);
        let stop_after_dispatch = stop.clone();
        let work_store = store.clone();
        let observed = Arc::new(AtomicUsize::new(0));
        let observed_by_worker = observed.clone();
        let worker = tokio::spawn(run_dispatch(receiver, move |_| {
            let work_store = work_store.clone();
            let observed = observed_by_worker.clone();
            let stop_after_dispatch = stop_after_dispatch.clone();
            async move {
                let dispatched = tokio::task::spawn_blocking(move || {
                    let mut database = work_store.open(organization)?;
                    database.dispatch_due_scheduled_agent_tasks()
                })
                .await
                .map_err(|_| Error::Storage)??;
                observed.store(dispatched, Ordering::SeqCst);
                if dispatched > 0 {
                    let _ = stop_after_dispatch.send(true);
                }
                Ok(dispatched)
            }
        }));
        tokio::time::timeout(Duration::from_secs(5), worker)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(observed.load(Ordering::SeqCst), 1);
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
    async fn only_a_server_stopping_error_ends_the_worker() {
        let (_stop, receiver) = watch::channel(false);
        let calls = AtomicUsize::new(0);
        let outcome = run_dispatch(receiver, |_| {
            let first = calls.fetch_add(1, Ordering::SeqCst) == 0;
            async move {
                Err(if first {
                    Error::Storage
                } else {
                    Error::AuditInvalid
                })
            }
        })
        .await;
        assert!(matches!(outcome, Err(Error::AuditInvalid)));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }
}
