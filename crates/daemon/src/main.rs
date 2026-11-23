use botbook_core::{DriverKind, Error, Execution};
use botbook_daemon::{lock, primary_org, store};
use botbook_drivers::{AgentDriver, MockDriver};
use std::{future::IntoFuture, net::SocketAddr, time::Duration};

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let store = store()?;
    let _lock = lock(&store)?;
    let org = primary_org(&store)?;
    let mut database = store.open(org)?;
    database.verify_audit()?;
    database.recover()?;
    drop(database);
    let address: SocketAddr = std::env::var("BIND_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8080".into())
        .parse()?;
    // Transport TLS is not implemented yet: never allow direct non-loopback exposure.
    if !address.ip().is_loopback() {
        return Err(Error::Forbidden.into());
    }
    let listener = tokio::net::TcpListener::bind(address).await?;
    let app = botbook_api::router(store.clone());
    let interval = std::env::var("MOCK_WORKER_INTERVAL_MS")
        .ok()
        .map(|v| v.parse::<u64>())
        .transpose()?
        .unwrap_or(100);
    if !(10..=5000).contains(&interval) {
        return Err(Error::InvalidInput.into());
    }
    let (stop, mut receiver) = tokio::sync::watch::channel(false);
    let mut server_stop = receiver.clone();
    let server = axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            let _ = server_stop.changed().await;
        })
        .into_future();
    let mut worker = tokio::spawn(async move {
        loop {
            let store = store.clone();
            tokio::task::spawn_blocking(move || -> botbook_core::Result<()> {
                let mut org = store.open(org)?;
                if let Some(task) = org.claim()? {
                    let context = org.context_for_worker(task.id)?;
                    let result = match &task.execution {
                        Execution::Mock | Execution::Agent => {
                            match org.profile_for_worker(task.profile_id)?.kind {
                                DriverKind::Mock => {
                                    MockDriver.answer_with_context(&task.input, context.as_ref())
                                }
                                DriverKind::ClaudeCli | DriverKind::CodexCli => {
                                    Err(Error::DriverUnavailable)
                                }
                            }
                        }
                        Execution::Mechanical { operation } => {
                            botbook_drivers::mechanical::run(operation, &task.input)
                        }
                    };
                    match result {
                        Ok(answer) => org.complete(task.id, &answer)?,
                        Err(error) => org.fail(task.id, &error)?,
                    };
                }
                Ok(())
            })
            .await
            .map_err(|_| Error::Storage)??;
            tokio::select! {
                _=tokio::time::sleep(Duration::from_millis(interval)) => {},
                _=receiver.changed() => return Ok::<(),Error>(()),
            }
        }
    });
    tokio::pin!(server);
    tokio::select! {
        result=&mut server => { result?; },
        result=&mut worker => { result??; return Err(Error::Storage.into()); },
        result=shutdown_signal() => { result?; let _=stop.send(true); let _=tokio::time::timeout(Duration::from_secs(5),server).await; worker.await??; },
    }
    Ok(())
}

async fn shutdown_signal() -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        tokio::select! { result=tokio::signal::ctrl_c()=>result, _=terminate.recv()=>Ok(()) }
    }
    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c().await
    }
}
