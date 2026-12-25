use botbook_core::collaboration::WebAccess;
use botbook_core::diagnostics::{DiagnosticKind, Severity};
use botbook_core::log::{Level, emit as log};
use botbook_core::{DriverKind, Error, Execution};
use botbook_daemon::{lock, primary_org, store};
use botbook_drivers::MockDriver;
use std::{future::IntoFuture, net::SocketAddr, time::Duration};

fn read_agent_setting(
    root: &std::path::Path,
    org_id: botbook_core::Uuid,
    agent_id: botbook_core::Uuid,
    filename: &str,
) -> Option<String> {
    let store = botbook_store::Store::new(root).ok()?;
    let settings = store.open(org_id).ok()?.worker_agent_settings().ok()?;
    match filename {
        "agent_effort.json" => settings.efforts.get(&agent_id).cloned(),
        "agent_models.json" => settings.models.get(&agent_id).cloned(),
        _ => None,
    }
}

fn read_agent_effort(
    root: &std::path::Path,
    org_id: botbook_core::Uuid,
    agent_id: botbook_core::Uuid,
) -> Option<String> {
    read_agent_setting(root, org_id, agent_id, "agent_effort.json")
}

/// The server log names the tool and the host only: a query or a path can carry private text.
fn log_web_use(task: botbook_core::Uuid, steps: &[String]) {
    let calls: Vec<String> = steps.iter().filter_map(|step| web_summary(step)).collect();
    if !calls.is_empty() {
        log(
            Level::Info,
            "task_web_access",
            serde_json::json!({"task_id": task, "calls": calls}),
        );
    }
}

fn web_summary(step: &str) -> Option<String> {
    if step.starts_with("WebSearch: ") {
        return Some("WebSearch".to_owned());
    }
    let address = step.strip_prefix("WebFetch: ")?;
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    Some(format!("WebFetch {host}"))
}

#[derive(Debug, Clone, Default)]
struct AgentActivityRecord {
    task_id: Option<botbook_core::Uuid>,
    state: String,
    phase: String,
    started_at_ms: u64,
    finished_at_ms: Option<u64>,
    duration_ms: Option<u64>,
    thinking: Option<String>,
    tools: Vec<String>,
    files: Vec<String>,
    error_hint: Option<String>,
    /// The answer written so far.
    answer: Option<String>,
    steps: Vec<String>,
}

/// The last `limit` bytes of a text, cut on a character boundary.
fn tail(text: &str, limit: usize) -> String {
    let skip = text.len().saturating_sub(limit);
    let cut = (skip..=text.len())
        .find(|index| text.is_char_boundary(*index))
        .unwrap_or(text.len());
    text[cut..].to_owned()
}
fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn write_agent_activity(
    root: &std::path::Path,
    org_id: botbook_core::Uuid,
    agent_id: botbook_core::Uuid,
    record: AgentActivityRecord,
) {
    let dir = root.join("organizations").join(org_id.to_string());
    let path = dir.join("agent_activity.json");
    let mut map: serde_json::Map<String, serde_json::Value> = std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    map.insert(
        agent_id.to_string(),
        serde_json::json!({
            "task_id": record.task_id,
            "state": record.state,
            "phase": record.phase,
            "started_at_ms": record.started_at_ms,
            "finished_at_ms": record.finished_at_ms,
            "duration_ms": record.duration_ms,
            "thinking": record.thinking,
            "tools": record.tools,
            "files": record.files,
            "error_hint": record.error_hint,
            "answer": record.answer,
            "steps": record.steps,
        }),
    );
    if std::fs::create_dir_all(&dir).is_ok()
        && let Ok(bytes) = serde_json::to_vec_pretty(&map)
    {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

fn extract_think_block(answer: &str) -> Option<String> {
    let start = answer.find("<think>")?;
    let rest = &answer[start + 7..];
    let end = rest.find("</think>")?;
    let trimmed = rest[..end].trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.chars().take(1400).collect())
    }
}

fn routing_failure_hint(
    observations: &[botbook_drivers::router::ProfileRuntime],
    fallback: &str,
) -> String {
    for obs in observations {
        if matches!(
            obs.source,
            botbook_drivers::router::ProfileSource::SubscriptionCli(DriverKind::ClaudeCli)
        ) {
            if !obs.logged_in {
                return "Claude profil ni prijavljen — odpri Modeli & Profili in vstavi Claude token."
                    .to_owned();
            }
            if !obs.claude_subscription_opt_in {
                return "Claude profil nima omogočenega soglasja za naročnino — odpri Modeli & Profili in klikni ✓ Omogoči Claude naročnino."
                    .to_owned();
            }
        }
        if !obs.logged_in {
            return "Profil ni prijavljen — odpri Modeli & Profili in poveži račun.".to_owned();
        }
        if !obs.available {
            return "AI ponudnik ali lokalni Ollama strežnik trenutno ni dosegljiv — preveri status pod Modeli & Profili."
                .to_owned();
        }
    }
    fallback.to_owned()
}

/// The model chosen for this run: the agent's own on its primary profile, or the one chosen for
/// the backup profile which took over. `None` means the profile's default.
fn read_agent_model(
    root: &std::path::Path,
    org_id: botbook_core::Uuid,
    agent_id: botbook_core::Uuid,
    profile_id: botbook_core::Uuid,
    on_backup: bool,
) -> Option<String> {
    if !on_backup {
        return read_agent_setting(root, org_id, agent_id, "agent_models.json");
    }
    let store = botbook_store::Store::new(root).ok()?;
    let mut settings = store.open(org_id).ok()?.worker_agent_settings().ok()?;
    settings
        .backup_models
        .remove(&agent_id)?
        .remove(&profile_id)
}

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        log(
            Level::Error,
            "daemon_failed",
            serde_json::json!({"error": error.to_string()}),
        );
        botbook_daemon::lifecycle_log::emit(
            botbook_daemon::lifecycle_log::Component::Daemon,
            botbook_daemon::lifecycle_log::Event::Failure,
            botbook_daemon::lifecycle_log::Outcome::Error,
            None,
        );
        if let Ok(store) = store() {
            store.diagnostics().record(
                DiagnosticKind::DaemonFailure,
                Severity::Error,
                error.downcast_ref::<Error>(),
                primary_org(&store).ok(),
                None,
            );
        }
        std::process::exit(1);
    }
}
/// Usage rules need a recent percent for every account they limit by percent.
async fn account_percents(store: botbook_store::Store, org: botbook_core::Uuid) {
    loop {
        let task_store = store.clone();
        let outcome = tokio::task::spawn_blocking(move || -> botbook_core::Result<()> {
            let mut database = task_store.open(org)?;
            for (profile, kind, paths) in database.accounts_with_percent_rules()? {
                if !matches!(
                    kind,
                    botbook_core::DriverKind::ClaudeCli | botbook_core::DriverKind::CodexCli
                ) || !botbook_drivers::k3s_cli_sandbox::is_available()
                {
                    continue;
                }
                let percent = botbook_drivers::k3s_cli_sandbox::read_limits(
                    org,
                    profile,
                    kind,
                    &paths.config,
                    &paths.workspace,
                )
                .ok()
                .and_then(|report| report.used_percent());
                match percent {
                    Some(percent) => database.record_account_percent(profile, percent)?,
                    None => log(
                        Level::Warn,
                        "account_percent_unreadable",
                        serde_json::json!({ "profile_id": profile }),
                    ),
                }
            }
            Ok(())
        })
        .await;
        if !matches!(outcome, Ok(Ok(()))) {
            log(
                Level::Error,
                "account_percent_failed",
                serde_json::json!({}),
            );
        }
        tokio::time::sleep(Duration::from_secs(600)).await;
    }
}
async fn weekly_backups(store: botbook_store::Store, org: botbook_core::Uuid) {
    loop {
        let task_store = store.clone();
        let outcome = tokio::task::spawn_blocking(move || {
            let dir = task_store
                .root()
                .join("organizations")
                .join(org.to_string())
                .join("backups");
            task_store
                .open(org)?
                .weekly_backup(&dir, u128::from(now_unix_ms()))
        })
        .await;
        // Old conversations go only after the week's backup had its chance to keep them.
        let days = std::env::var("BOTBOOK_SESSION_RETENTION_DAYS")
            .ok()
            .and_then(|value| value.trim().parse::<u32>().ok())
            .unwrap_or(30);
        if days > 0 && matches!(outcome, Ok(Ok(_))) {
            let cutoff =
                i64::try_from(now_unix_ms() / 1000).unwrap_or(0) - i64::from(days) * 86_400;
            let task_store = store.clone();
            match tokio::task::spawn_blocking(move || {
                task_store.open(org)?.expire_sessions(cutoff, 3)
            })
            .await
            {
                Ok(Ok(0)) => {}
                Ok(Ok(count)) => log(
                    Level::Info,
                    "sessions_expired",
                    serde_json::json!({ "count": count }),
                ),
                _ => log(Level::Error, "session_expiry_failed", serde_json::json!({})),
            }
        }
        match outcome {
            Ok(Ok(Some(filename))) => log(
                Level::Info,
                "weekly_backup_created",
                serde_json::json!({ "filename": filename }),
            ),
            Ok(Ok(None)) => {}
            _ => log(Level::Error, "weekly_backup_failed", serde_json::json!({})),
        }
        tokio::time::sleep(Duration::from_secs(3600)).await;
    }
}
async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let startup_started = std::time::Instant::now();
    let store = store()?;
    let _lock = lock(&store)?;
    botbook_core::log::keep_errors_in(store.root());
    botbook_daemon::install_panic_diagnostics(&store);
    let initial_org = if store.root().join("organization.json").exists() {
        let org = primary_org(&store)?;
        let mut database = store.open(org)?;
        database.verify_audit()?;
        database.recover()?;
        database.recover_telegram_deliveries()?;
        database.recover_bridge_messages()?;
        drop(database);
        Some(org)
    } else {
        None
    };
    let address: SocketAddr = std::env::var("BIND_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8080".into())
        .parse()?;
    // Transport TLS is not implemented yet: never allow direct non-loopback exposure.
    if !address.ip().is_loopback() {
        return Err(Error::Forbidden.into());
    }
    let listener = tokio::net::TcpListener::bind(address).await?;
    let runtime = std::sync::Arc::new(botbook_drivers::runtime::CliRuntime::from_env()?);
    let connections = std::sync::Arc::new(botbook_drivers::cli_connections::CliConnections::new());
    if !runtime.sandbox_available() {
        botbook_drivers::k3s_cli_sandbox::keep_warm(store.root().to_path_buf())?;
    }
    let origins = match std::env::var("UI_ORIGINS") {
        Ok(value) if value.trim().is_empty() => Vec::new(),
        Ok(value) => value
            .split(',')
            .map(|origin| origin.trim().to_owned())
            .collect(),
        Err(std::env::VarError::NotPresent) => Vec::new(),
        Err(_) => return Err(Error::InvalidInput.into()),
    };
    let discord_application_key = match std::env::var("DISCORD_APPLICATION_PUBLIC_KEY") {
        Ok(value) => Some(botbook_api::DiscordApplicationKey::parse(&value)?),
        Err(std::env::VarError::NotPresent) => None,
        Err(std::env::VarError::NotUnicode(_)) => return Err(Error::InvalidInput.into()),
    };
    let app = botbook_api::router_with_services_and_discord_key(
        store.clone(),
        runtime.clone(),
        connections.clone(),
        discord_application_key,
    )
    .layer(botbook_api::cors_layer(&origins)?);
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
    let channel_store = store.clone();
    let channel_stop = receiver.clone();
    let collaboration_store = store.clone();
    let collaboration_stop = receiver.clone();
    let lifecycle = store.clone();
    let backup_store = store.clone();
    let percent_store = store.clone();
    let runtime_control = runtime.clone();
    let diagnostic_store = store.clone();
    let diagnostic_stop = receiver.clone();
    let server = axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            let _ = server_stop.changed().await;
        })
        .into_future();
    tokio::pin!(server);
    botbook_daemon::lifecycle_log::emit(
        botbook_daemon::lifecycle_log::Component::HttpServer,
        botbook_daemon::lifecycle_log::Event::Started,
        botbook_daemon::lifecycle_log::Outcome::Ok,
        None,
    );
    let org = match initial_org {
        Some(org) => org,
        None => {
            // Fresh DATA_DIR without organization.json: serve the Web Setup Wizard until initialized.
            // The wizard asks for this secret, so only someone who can read this log can set up.
            eprintln!(
                "Botbook first-run setup token (enter it in the setup wizard): {}",
                botbook_api::setup_token()
            );
            loop {
                if store.root().join("organization.json").is_file() {
                    let org = primary_org(&store)?;
                    let mut database = store.open(org)?;
                    database.verify_audit()?;
                    database.recover()?;
                    database.recover_telegram_deliveries()?;
                    database.recover_bridge_messages()?;
                    drop(database);
                    break org;
                }
                tokio::select! {
                    _ = &mut server => {
                        botbook_daemon::lifecycle_log::emit(
                            botbook_daemon::lifecycle_log::Component::HttpServer,
                            botbook_daemon::lifecycle_log::Event::UnexpectedExit,
                            botbook_daemon::lifecycle_log::Outcome::Unexpected,
                            None,
                        );
                        return Err(Error::Storage.into());
                    }
                    result = shutdown_signal() => {
                        botbook_daemon::lifecycle_log::emit(
                            botbook_daemon::lifecycle_log::Component::Daemon,
                            botbook_daemon::lifecycle_log::Event::Stopping,
                            if result.is_ok() {
                                botbook_daemon::lifecycle_log::Outcome::Ok
                            } else {
                                botbook_daemon::lifecycle_log::Outcome::Error
                            },
                            None,
                        );
                        let _ = lifecycle.close_api();
                        let _ = stop.send(true);
                        runtime_control.shutdown();
                        let _ = tokio::task::spawn_blocking(move || connections.shutdown()).await;
                        let _ = (&mut server).await;
                        return result.map_err(|_| Error::Storage.into());
                    }
                    _ = tokio::time::sleep(Duration::from_millis(250)) => {}
                }
            }
        }
    };
    store.diagnostics().record(
        DiagnosticKind::DaemonStarted,
        Severity::Info,
        None,
        Some(org),
        None,
    );
    let mut worker = tokio::spawn(async move {
        loop {
            if *receiver.borrow() || receiver.has_changed().is_err() {
                return Ok::<(), Error>(());
            }
            let store = store.clone();
            let cycle_store = store.clone();
            let runtime = runtime.clone();
            let stop_seen = receiver.clone();
            let cycle = tokio::task::spawn_blocking(move || -> botbook_core::Result<()> {
                let stopping = || *stop_seen.borrow() || stop_seen.has_changed().is_err();
                let organization_id = org;
                let mut org = store.open(org)?;
                if let Some(claim) = org.claim_for_worker()? {
                    let (task, attempt_id) = claim.into_parts();
                    botbook_daemon::run_contained(&store, organization_id, task.id, || {
                    let attempt = botbook_daemon::WorkerAttemptContext::new(task.id, attempt_id);
                    org.validate_worker_attempt(attempt.task_id(), attempt.attempt_id())?;
                    log(
                        Level::Info,
                        "task_claimed",
                        serde_json::json!({
                            "task_id": task.id,
                            "attempt_id": attempt.attempt_id(),
                            "agent_id": task.agent_id,
                            "profile_id": task.profile_id,
                            "mechanical": matches!(task.execution, Execution::Mechanical { .. }),
                            "input_bytes": task.input.len(),
                        }),
                    );
                    let task_started_ms = now_unix_ms();
                    let task_started_instant = std::time::Instant::now();
                    // An agent's own model name belongs to its primary profile only.
                    let mut on_backup = false;
                    if matches!(task.execution, Execution::Mock | Execution::Agent) {
                        let (frozen_route, current_index) = org.route_for_running_task(task.id)?;
                        on_backup = current_index > 0;
                        let mut policy_route = frozen_route.clone();
                        if policy_route.links.is_empty() {
                            policy_route
                                .links
                                .push(botbook_core::routing::ChainLink::new(
                                    task.profile_id,
                                    botbook_core::routing::LinkMode::Auto,
                                ));
                        } else {
                            policy_route.links =
                                policy_route.links.into_iter().skip(current_index).collect();
                        }
                        let (observations, unsettled) =
                            botbook_daemon::routing::observe_route_profiles(
                                &mut org,
                                task.id,
                                &frozen_route,
                                task.profile_id,
                                &runtime,
                                store.root(),
                            )?;
                        // A probe cut short by the shutdown says nothing about the profile.
                        if stopping() {
                            return Err(Error::ServiceStopping);
                        }
                        let observed_at = botbook_daemon::routing::utc_now_seconds()?;
                        let decision = botbook_daemon::routing::select_agent_route(
                            &policy_route,
                            &observations,
                            botbook_daemon::routing::utc_hour_at(observed_at)?,
                        );
                        if let Some(error) =
                            botbook_daemon::routing::temporary_obstacle(&decision, &unsettled)
                        {
                            log(
                                Level::Warn,
                                "task_profile_unsettled",
                                serde_json::json!({
                                    "task_id": task.id,
                                    "profile_id": task.profile_id,
                                    "error": error.to_string(),
                                }),
                            );
                            if matches!(error, Error::ProfileBusy) {
                                org.defer_busy_profile(task.id)?;
                                return Ok(());
                            }
                            if org.defer_unprobed_profile(task.id)? {
                                return Ok(());
                            }
                        }
                        match decision.action {
                            botbook_drivers::router::RoutingAction::Execute(route)
                            | botbook_drivers::router::RoutingAction::NeedsApproval(route) => {
                                let selected_index = current_index + route.chain_index;
                                if selected_index != current_index {
                                    log(
                                        Level::Warn,
                                        "task_route_advanced",
                                        serde_json::json!({
                                            "task_id": task.id,
                                            "from_index": current_index,
                                            "to_index": selected_index,
                                            "observations": format!("{observations:?}"),
                                        }),
                                    );
                                    org.advance_route_to(task.id, selected_index)?;
                                    return Ok(());
                                }
                            }
                            botbook_drivers::router::RoutingAction::Defer(_) => {
                                if botbook_daemon::routing::should_defer_route(&decision) {
                                    log(
                                        Level::Warn,
                                        "task_deferred",
                                        serde_json::json!({
                                            "task_id": task.id,
                                            "profile_id": task.profile_id,
                                            "observations": format!("{observations:?}"),
                                        }),
                                    );
                                    if let Some(wake_at) =
                                        botbook_daemon::routing::next_window_wake_at(
                                            &policy_route,
                                            &decision,
                                            observed_at,
                                        )
                                    {
                                        org.defer_route_until_window_open(task.id, wake_at)?;
                                    } else {
                                        org.defer_unavailable_route(task.id)?;
                                    }
                                } else {
                                    log(
                                        Level::Error,
                                        "task_route_unavailable",
                                        serde_json::json!({
                                            "task_id": task.id,
                                            "profile_id": task.profile_id,
                                            "observations": format!("{observations:?}"),
                                        }),
                                    );
                                    let hint = routing_failure_hint(
                                        &observations,
                                        "Profil ni pripravljen za izvedbo — preveri Modeli & Profili.",
                                    );
                                    write_agent_activity(
                                        store.root(),
                                        organization_id,
                                        task.agent_id,
                                        AgentActivityRecord {
                                            task_id: Some(task.id),
                                            state: "error".to_owned(),
                                            phase: "Napaka profila".to_owned(),
                                            started_at_ms: task_started_ms,
                                            finished_at_ms: Some(now_unix_ms()),
                                            duration_ms: Some(
                                                task_started_instant.elapsed().as_millis() as u64,
                                            ),
                                            error_hint: Some(hint),
                                            ..Default::default()
                                        },
                                    );
                                    org.fail(task.id, &Error::DriverUnavailable)?;
                                }
                                return Ok(());
                            }
                            botbook_drivers::router::RoutingAction::Unavailable(reason) => {
                                log(
                                    Level::Error,
                                    "task_route_unavailable",
                                    serde_json::json!({
                                        "task_id": task.id,
                                        "profile_id": task.profile_id,
                                        "reason": format!("{reason:?}"),
                                        "observations": format!("{observations:?}"),
                                    }),
                                );
                                let hint = routing_failure_hint(
                                    &observations,
                                    &format!("Usmerjanje profila ni na voljo ({reason:?})."),
                                );
                                write_agent_activity(
                                    store.root(),
                                    organization_id,
                                    task.agent_id,
                                    AgentActivityRecord {
                                        task_id: Some(task.id),
                                        state: "error".to_owned(),
                                        phase: "Profil ni na voljo".to_owned(),
                                        started_at_ms: task_started_ms,
                                        finished_at_ms: Some(now_unix_ms()),
                                        duration_ms: Some(
                                            task_started_instant.elapsed().as_millis() as u64,
                                        ),
                                        error_hint: Some(hint),
                                        ..Default::default()
                                    },
                                );
                                org.fail(task.id, &Error::DriverUnavailable)?;
                                return Ok(());
                            }
                        }
                    }
                    write_agent_activity(
                        store.root(),
                        organization_id,
                        task.agent_id,
                        AgentActivityRecord {
                            task_id: Some(task.id),
                            state: "working".to_owned(),
                            phase: "Razmišljam...".to_owned(),
                            started_at_ms: task_started_ms,
                            ..Default::default()
                        },
                    );
                    let mut live_cli_progress =
                        botbook_drivers::k3s_cli_sandbox::LiveCliProgress::default();
                    let mut cli_error_hint: Option<String> = None;
                    let mut web_unreported = false;
                    let web_seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
                    let web_log: botbook_drivers::cli_runner::WebLog = {
                        let seen = web_seen.clone();
                        std::sync::Arc::new(move |call: String| {
                            if let Ok(mut seen) = seen.lock()
                                && seen.len() < 40
                            {
                                seen.push(call);
                            }
                        })
                    };
                    let mut local_model: Option<String> = None;
                    let context = org.context_for_worker(task.id)?;
                    // A model which asks for an earlier conversation is asked once more with it.
                    let may_recall =
                        org.task_from_person(task.id)? && !org.task_is_untrusted(task.id)?;
                    let mut context = context;
                    let mut recalled = false;
                    let mut spent_before: Option<botbook_core::usage::TokenUsage> = None;
                    let result = loop {
                    let attempt_result = match &task.execution {
                        Execution::Mock | Execution::Agent => (|| {
                            let profile = org.profile_for_task(task.id)?;
                            let mut organization = org.organization_context_for_task(task.id)?;
                            organization.collaboration =
                                org.collaboration_context_for_task(task.id)?;
                            organization.from_person = org.task_from_person(task.id)?;
                            organization.proactivity = org.proactivity_for_task(task.id)?;
                            organization.agent_material = org.agent_material_for_task(task.id)?;
                            match profile.kind {
                                DriverKind::Mock => {
                                    botbook_daemon::run_task_tool_loop_with_attempt(
                                        &mut org,
                                        task.id,
                                        &MockDriver,
                                        &task.input,
                                        context.as_ref(),
                                        &organization,
                                        &attempt,
                                    )
                                }
                                DriverKind::OpenAiEndpoint => {
                                    let configuration = org.endpoint_for_task(task.id)?;
                                    let effort = read_agent_effort(
                                        store.root(),
                                        organization_id,
                                        task.agent_id,
                                    );
                                    let custom_model = read_agent_model(
                                        store.root(),
                                        organization_id,
                                        task.agent_id,
                                        profile.id,
                                        on_backup,
                                    );
                                    let model = custom_model.unwrap_or(configuration.model);
                                    if matches!(
                                        configuration.source,
                                        botbook_core::endpoint::EndpointSource::Local
                                    ) {
                                        local_model = Some(model.clone());
                                    }
                                    let mut driver =
                                        botbook_drivers::openai_endpoint::OpenAiEndpoint::new(
                                            botbook_drivers::openai_endpoint::Config {
                                                origin: configuration.origin,
                                                model,
                                                source: configuration.source,
                                                api_key: configuration.api_key,
                                                api_key_opt_in: configuration.api_key_opt_in,
                                            },
                                        )?
                                        .with_reasoning_effort(effort);
                                    if matches!(
                                        configuration.source,
                                        botbook_core::endpoint::EndpointSource::Local
                                    ) && let Some(managed_origin) =
                                        botbook_drivers::local_models::resolve_managed_ollama_origin_blocking()
                                    {
                                        driver =
                                            driver.with_managed_local_origin(&managed_origin)?;
                                    }
                                    // A local model is watched while it writes.
                                    let seen = std::sync::Arc::new(std::sync::Mutex::new((
                                        std::time::Instant::now(),
                                        String::new(),
                                    )));
                                    let watched = seen.clone();
                                    let act_root = store.root().to_path_buf();
                                    let (act_agent, act_task) = (task.agent_id, task.id);
                                    driver = driver.with_progress(std::sync::Arc::new(
                                        move |answer: &str, thinking: &str| {
                                            let Ok(mut state) = watched.lock() else {
                                                return;
                                            };
                                            state.1 = tail(thinking, 6000);
                                            if state.0.elapsed() < Duration::from_millis(250) {
                                                return;
                                            }
                                            state.0 = std::time::Instant::now();
                                            write_agent_activity(
                                                &act_root,
                                                organization_id,
                                                act_agent,
                                                AgentActivityRecord {
                                                    task_id: Some(act_task),
                                                    state: "working".to_owned(),
                                                    phase: if answer.is_empty() {
                                                        "Razmišljam...".to_owned()
                                                    } else {
                                                        "Pišem odgovor...".to_owned()
                                                    },
                                                    started_at_ms: task_started_ms,
                                                    thinking: (!state.1.is_empty())
                                                        .then(|| state.1.clone()),
                                                    answer: (!answer.is_empty())
                                                        .then(|| answer.to_owned()),
                                                    ..Default::default()
                                                },
                                            );
                                        },
                                    ));
                                    let outcome = botbook_daemon::run_task_tool_loop_with_attempt(
                                        &mut org,
                                        task.id,
                                        &driver,
                                        &task.input,
                                        context.as_ref(),
                                        &organization,
                                        &attempt,
                                    );
                                    // Keep the reasoning for the finished message.
                                    if let Ok(state) = seen.lock() {
                                        live_cli_progress.thinking.clone_from(&state.1);
                                    }
                                    outcome
                                }
                                DriverKind::ClaudeCli
                                | DriverKind::CodexCli
                                | DriverKind::AntigravityCli => {
                                    // Its own tools cannot be switched off from here.
                                    if profile.kind == DriverKind::AntigravityCli
                                        && org.task_is_untrusted(task.id)?
                                    {
                                        return Err(Error::DriverUnavailable);
                                    }
                                    // Antigravity has its own web; Codex in a pod reports no use.
                                    web_unreported |= profile.kind == DriverKind::AntigravityCli
                                        || (profile.kind == DriverKind::CodexCli
                                            && org.web_access_for_task(task.id)? != WebAccess::Off);
                                    let paths = org.task_profile_paths(task.id)?;
                                    let effort = read_agent_effort(
                                        store.root(),
                                        organization_id,
                                        task.agent_id,
                                    );
                                    let custom_model = read_agent_model(
                                        store.root(),
                                        organization_id,
                                        task.agent_id,
                                        profile.id,
                                        on_backup,
                                    );
                                    if !runtime.sandbox_available()
                                        && botbook_drivers::k3s_cli_sandbox::is_available()
                                        && matches!(
                                            profile.kind,
                                            DriverKind::ClaudeCli
                                                | DriverKind::CodexCli
                                                | DriverKind::AntigravityCli
                                        )
                                    {
                                        let prompt = botbook_drivers::cli_runner::encode_prompt(
                                            &task.input,
                                            context.as_ref(),
                                            Some(&organization),
                                        )?;
                                        let prompt = String::from_utf8(prompt)
                                            .map_err(|_| Error::DriverUnavailable)?;
                                        let act_root = store.root().to_path_buf();
                                        let act_agent = task.agent_id;
                                        let act_task = task.id;
                                        match botbook_drivers::k3s_cli_sandbox::run_task_with_progress(
                                            organization_id,
                                            profile.id,
                                            profile.kind,
                                            &paths.workspace,
                                            &prompt,
                                            effort.as_deref(),
                                            custom_model.as_deref(),
                                            org.web_access_for_task(task.id)?,
                                            |prog| {
                                                live_cli_progress = prog.clone();
                                                write_agent_activity(
                                                    &act_root,
                                                    organization_id,
                                                    act_agent,
                                                    AgentActivityRecord {
                                                        task_id: Some(act_task),
                                                        state: "working".to_owned(),
                                                        phase: if prog.phase.is_empty() {
                                                            "Razmišljam...".to_owned()
                                                        } else {
                                                            prog.phase.clone()
                                                        },
                                                        started_at_ms: task_started_ms,
                                                        thinking: if prog.thinking.is_empty() {
                                                            None
                                                        } else {
                                                            Some(prog.thinking.clone())
                                                        },
                                                        tools: prog.tools.clone(),
                                                        files: prog.files.clone(),
                                                        answer: (!prog.answer.is_empty())
                                                            .then(|| prog.answer.clone()),
                                                        steps: prog.steps.clone(),
                                                        ..Default::default()
                                                    },
                                                );
                                            },
                                        ) {
                                            Ok(resp) => {
                                                Ok(botbook_daemon::TaskRunOutcome::Complete(resp))
                                            }
                                            Err((err, hint)) => {
                                                cli_error_hint = hint;
                                                Err(err)
                                            }
                                        }
                                    } else {
                                        let driver = runtime.runner(
                                            store.root(),
                                            &profile,
                                            paths.home,
                                            paths.config,
                                            paths.workspace,
                                        )?
                                        .with_web(org.web_access_for_task(task.id)?)
                                        .with_web_log(web_log.clone());
                                        botbook_daemon::run_task_tool_loop_with_attempt(
                                            &mut org,
                                            task.id,
                                            &driver,
                                            &task.input,
                                            context.as_ref(),
                                            &organization,
                                            &attempt,
                                        )
                                    }
                                }
                                DriverKind::Acp => {
                                    // An ACP agent keeps its own shell, file and network tools.
                                    if org.task_is_untrusted(task.id)? {
                                        return Err(Error::DriverUnavailable);
                                    }
                                    let paths = org.task_profile_paths(task.id)?;
                                    let driver = runtime.acp_runner(
                                        store.root(),
                                        &profile,
                                        paths.home,
                                        paths.config,
                                        paths.workspace,
                                    )?;
                                    botbook_daemon::run_task_tool_loop_with_attempt(
                                        &mut org,
                                        task.id,
                                        &driver,
                                        &task.input,
                                        context.as_ref(),
                                        &organization,
                                        &attempt,
                                    )
                                }
                            }
                        })(),
                        Execution::Mechanical { operation } => {
                            botbook_drivers::mechanical::run(operation, &task.input)
                                .map(botbook_drivers::DriverResponse::unmeasured)
                                .map(botbook_daemon::TaskRunOutcome::Complete)
                        }
                    };
                    let words = match &attempt_result {
                        Ok(botbook_daemon::TaskRunOutcome::Complete(response))
                            if may_recall && !recalled =>
                        {
                            botbook_drivers::cli_runner::history_request(&response.answer)
                                .map(str::to_owned)
                        }
                        _ => None,
                    };
                    let Some(words) = words else {
                        break attempt_result;
                    };
                    if let Ok(botbook_daemon::TaskRunOutcome::Complete(response)) = &attempt_result
                    {
                        spent_before = response.usage;
                    }
                    recalled = true;
                    let found = org.recall_for_task(task.id, &words)?;
                    log(
                        Level::Info,
                        "task_recalled_history",
                        serde_json::json!({ "task_id": task.id, "found_bytes": found.len() }),
                    );
                    let mut with_history = context.take().unwrap_or(botbook_core::SessionContext {
                        frozen: true,
                        session_id: task.session_id.unwrap_or(task.id),
                        revision: 0,
                        trust: botbook_core::ContextTrust::UntrustedData,
                        summary: String::new(),
                        messages: Vec::new(),
                        truncated: false,
                    });
                    with_history.summary = format!(
                        "Earlier exchanges you asked for. Answer the request now.\n\n{}",
                        if found.is_empty() { "None exist." } else { &found }
                    );
                    context = Some(with_history);
                    };
                    // Both runs cost tokens, so both are recorded.
                    let result = result.map(|outcome| match outcome {
                        botbook_daemon::TaskRunOutcome::Complete(mut response) => {
                            if let (Some(first), Some(last)) = (spent_before, response.usage) {
                                response.usage = Some(botbook_core::usage::TokenUsage {
                                    input: first.input.saturating_add(last.input),
                                    cached_input: first.cached_input.saturating_add(last.cached_input),
                                    output: first.output.saturating_add(last.output),
                                });
                            }
                            botbook_daemon::TaskRunOutcome::Complete(response)
                        }
                        other => other,
                    });
                    match org.validate_worker_attempt(attempt.task_id(), attempt.attempt_id()) {
                        Ok(()) => {}
                        Err(Error::Conflict) => return Ok(()),
                        Err(error) => return Err(error),
                    }
                    // The shutdown cancels running drivers; that is not the task's failure.
                    if result.is_err() && stopping() {
                        return Err(Error::ServiceStopping);
                    }
                    if let Ok(seen) = web_seen.lock() {
                        live_cli_progress.steps.extend(seen.iter().cloned());
                    }
                    log_web_use(task.id, &live_cli_progress.steps);
                    // Recorded before the answer is published to anyone.
                    let used_web = web_unreported
                        || live_cli_progress.tools.iter().any(|t| t.starts_with("Web"))
                        || live_cli_progress.steps.iter().any(|s| web_summary(s).is_some());
                    if used_web {
                        org.mark_task_web_used(task.id)?;
                    }
                    let elapsed_ms = task_started_instant.elapsed().as_millis() as u64;
                    log(
                        if result.is_err() { Level::Error } else { Level::Info },
                        "task_run_finished",
                        serde_json::json!({
                            "task_id": task.id,
                            "profile_id": task.profile_id,
                            "duration_ms": elapsed_ms,
                            "outcome": match &result {
                                Ok(botbook_daemon::TaskRunOutcome::WaitingForBus) => "waiting_for_bus",
                                Ok(botbook_daemon::TaskRunOutcome::WaitingForQuestion) => "waiting_for_question",
                                Ok(botbook_daemon::TaskRunOutcome::Complete(_)) => "complete",
                                Err(_) => "error",
                            },
                            "answer_bytes": match &result {
                                Ok(botbook_daemon::TaskRunOutcome::Complete(r)) => Some(r.answer.len()),
                                _ => None,
                            },
                            "error": result.as_ref().err().map(ToString::to_string),
                        }),
                    );
                    match result {
                        Ok(botbook_daemon::TaskRunOutcome::WaitingForBus) => {}
                        Ok(botbook_daemon::TaskRunOutcome::WaitingForQuestion) => {}
                        Ok(botbook_daemon::TaskRunOutcome::Complete(response)) => {
                            let final_thinking = if !live_cli_progress.thinking.is_empty() {
                                Some(live_cli_progress.thinking.clone())
                            } else {
                                extract_think_block(&response.answer)
                            };
                            write_agent_activity(
                                store.root(),
                                organization_id,
                                task.agent_id,
                                AgentActivityRecord {
                                    task_id: Some(task.id),
                                    state: "done".to_owned(),
                                    phase: "Zaključeno".to_owned(),
                                    started_at_ms: task_started_ms,
                                    finished_at_ms: Some(now_unix_ms()),
                                    duration_ms: Some(elapsed_ms),
                                    thinking: final_thinking,
                                    tools: live_cli_progress.tools.clone(),
                                    files: live_cli_progress.files.clone(),
                                    steps: live_cli_progress.steps.clone(),
                                    answer: None,
                                    error_hint: None,
                                },
                            );
                            // A usage figure we cannot store must not discard the answer.
                            if let Some(tokens) = response.usage
                                && let Err(error) = org.record_task_tokens(task.id, tokens)
                            {
                                log(
                                    Level::Warn,
                                    "task_usage_rejected",
                                    serde_json::json!({"task_id": task.id, "error": error.to_string()}),
                                );
                            }
                            match org.complete_collaboration_task(task.id, &response.answer) {
                                Ok(true) => {}
                                Ok(false) => match org.complete(task.id, &response.answer) {
                                    Ok(()) => {}
                                    Err(
                                        error @ (Error::Forbidden
                                        | Error::Unauthorized
                                        | Error::Conflict
                                        | Error::InvalidInput
                                        | Error::NotFound),
                                    ) => {
                                        log(
                                            Level::Error,
                                            "task_result_rejected",
                                            serde_json::json!({"task_id": task.id, "error": error.to_string()}),
                                        );
                                        store.diagnostics().record(
                                            DiagnosticKind::TaskFailure,
                                            Severity::Error,
                                            Some(&error),
                                            Some(organization_id),
                                            Some(task.id),
                                        );
                                        org.fail(task.id, &error)?;
                                    }
                                    Err(error) => return Err(error),
                                },
                                Err(
                                    error @ (Error::Forbidden
                                    | Error::Unauthorized
                                    | Error::Conflict
                                    | Error::InvalidInput
                                    | Error::NotFound),
                                ) => {
                                        log(
                                            Level::Error,
                                            "task_result_rejected",
                                            serde_json::json!({"task_id": task.id, "error": error.to_string()}),
                                        );
                                    store.diagnostics().record(
                                        DiagnosticKind::TaskFailure,
                                        Severity::Error,
                                        Some(&error),
                                        Some(organization_id),
                                        Some(task.id),
                                    );
                                    org.fail(task.id, &error)?;
                                }
                                Err(error) => return Err(error),
                            }
                        }
                        Err(Error::QuotaExhausted) => {
                            store.diagnostics().record(
                                DiagnosticKind::TaskFailure,
                                Severity::Warning,
                                Some(&Error::QuotaExhausted),
                                Some(organization_id),
                                Some(task.id),
                            );
                            org.advance_route_after_quota(task.id)?;
                        }
                        Err(Error::ProfileBusy) => org.defer_busy_profile(task.id)?,
                        // The agent's backup queue takes over when its profile cannot be reached.
                        Err(
                            error @ (Error::DriverUnavailable
                            | Error::ProviderLoginRequired
                            | Error::SandboxUnavailable
                            | Error::SubscriptionRequired),
                        ) if org.advance_route_to_backup(task.id)? => {
                            log(
                                Level::Warn,
                                "task_fell_back_to_backup",
                                serde_json::json!({"task_id": task.id, "error": error.to_string()}),
                            );
                            store.diagnostics().record(
                                DiagnosticKind::TaskFailure,
                                Severity::Warning,
                                Some(&error),
                                Some(organization_id),
                                Some(task.id),
                            );
                        }
                        Err(error) => {
                            let hint = cli_error_hint.unwrap_or_else(|| match error {
                                Error::SubscriptionRequired => {
                                    "Profil zahteva potrditev naročnine — odpri Modeli & Profili in klikni ✓ Omogoči Claude naročnino."
                                        .to_owned()
                                }
                                Error::ProviderLoginRequired => {
                                    "Profil ni prijavljen — odpri Modeli & Profili in poveži račun."
                                        .to_owned()
                                }
                                Error::SandboxUnavailable => {
                                    "Izoliran CLI sandbox ni na voljo.".to_owned()
                                }
                                Error::DriverUnavailable if local_model.is_some() => {
                                    format!(
                                        "Lokalni model {} ni vrnil uporabnega odgovora — preveri, ali je nameščen in ali Ollama teče (Modeli & Profili). Podrobnosti so v docker logs.",
                                        local_model.as_deref().unwrap_or_default()
                                    )
                                }
                                Error::DriverUnavailable => {
                                    "AI ponudnik ali lokalni Ollama strežnik ni bil dosegljiv ali pa model ni odgovoril."
                                        .to_owned()
                                }
                                _ => format!("Napaka pri izvedbi ({error})."),
                            });
                            write_agent_activity(
                                store.root(),
                                organization_id,
                                task.agent_id,
                                AgentActivityRecord {
                                    task_id: Some(task.id),
                                    state: "error".to_owned(),
                                    phase: "Napaka".to_owned(),
                                    started_at_ms: task_started_ms,
                                    finished_at_ms: Some(now_unix_ms()),
                                    duration_ms: Some(elapsed_ms),
                                    thinking: if live_cli_progress.thinking.is_empty() {
                                        None
                                    } else {
                                        Some(live_cli_progress.thinking.clone())
                                    },
                                    tools: live_cli_progress.tools.clone(),
                                    files: live_cli_progress.files.clone(),
                                    steps: live_cli_progress.steps.clone(),
                                    answer: None,
                                    error_hint: Some(hint),
                                },
                            );
                            store.diagnostics().record(
                                DiagnosticKind::TaskFailure,
                                Severity::Error,
                                Some(&error),
                                Some(organization_id),
                                Some(task.id),
                            );
                            org.fail(task.id, &error)?;
                        }
                    };
                    Ok(())
                    })?;
                }
                Ok(())
            })
            .await
            .map_err(|_| Error::Storage)?;
            let pause = match cycle {
                Ok(()) => Duration::from_millis(interval),
                Err(error) if error.stops_server() => return Err(error),
                Err(error) => {
                    botbook_daemon::report_cycle_failure(&cycle_store, org, "task", &error);
                    botbook_daemon::RETRY_DELAY
                }
            };
            tokio::select! {
                _=tokio::time::sleep(pause) => {},
                _=receiver.changed() => return Ok::<(),Error>(()),
            }
        }
    });
    botbook_daemon::lifecycle_log::emit(
        botbook_daemon::lifecycle_log::Component::TaskWorker,
        botbook_daemon::lifecycle_log::Event::Started,
        botbook_daemon::lifecycle_log::Outcome::Ok,
        None,
    );
    if std::env::var("BOTBOOK_AUTO_BACKUP").as_deref() != Ok("0") {
        // Checked hourly; the store decides whether a week has passed. It ends with the runtime.
        tokio::spawn(weekly_backups(backup_store, org));
    }
    tokio::spawn(account_percents(percent_store, org));
    tokio::spawn(async {
        loop {
            let _ =
                tokio::task::spawn_blocking(botbook_drivers::desktop_containers::restore_services)
                    .await;
            tokio::time::sleep(Duration::from_secs(120)).await;
        }
    });
    let mut channels = tokio::spawn(botbook_daemon::channel_supervisor::run(
        channel_store,
        org,
        channel_stop,
    ));
    botbook_daemon::lifecycle_log::emit(
        botbook_daemon::lifecycle_log::Component::ChannelSupervisor,
        botbook_daemon::lifecycle_log::Event::Started,
        botbook_daemon::lifecycle_log::Outcome::Ok,
        None,
    );
    let mut collaboration = tokio::spawn(botbook_daemon::collaboration_worker::run(
        collaboration_store,
        org,
        collaboration_stop,
    ));
    botbook_daemon::lifecycle_log::emit(
        botbook_daemon::lifecycle_log::Component::CollaborationWorker,
        botbook_daemon::lifecycle_log::Event::Started,
        botbook_daemon::lifecycle_log::Outcome::Ok,
        None,
    );
    let mut diagnostic_worker = tokio::spawn(botbook_daemon::diagnostic_worker::run(
        diagnostic_store,
        org,
        diagnostic_stop,
    ));
    botbook_daemon::lifecycle_log::emit(
        botbook_daemon::lifecycle_log::Component::DiagnosticForwarder,
        botbook_daemon::lifecycle_log::Event::Started,
        botbook_daemon::lifecycle_log::Outcome::Ok,
        None,
    );
    botbook_daemon::lifecycle_log::emit(
        botbook_daemon::lifecycle_log::Component::Daemon,
        botbook_daemon::lifecycle_log::Event::Started,
        botbook_daemon::lifecycle_log::Outcome::Ok,
        Some(startup_started.elapsed()),
    );
    // Never detach a worker with an outstanding SQLite/HTTP cycle. The daemon lock must
    // outlive all cooperative joins and channel recovery, on failures as well as signals.
    let (finished, mut outcome) = tokio::select! {
        _=&mut server => {
            botbook_daemon::lifecycle_log::emit(
                botbook_daemon::lifecycle_log::Component::HttpServer,
                botbook_daemon::lifecycle_log::Event::UnexpectedExit,
                botbook_daemon::lifecycle_log::Outcome::Unexpected,
                None,
            );
            (1,Err(Error::Storage))
        },
        result=&mut worker => {
            botbook_daemon::lifecycle_log::emit(
                botbook_daemon::lifecycle_log::Component::TaskWorker,
                botbook_daemon::lifecycle_log::Event::UnexpectedExit,
                botbook_daemon::lifecycle_log::Outcome::Unexpected,
                None,
            );
            (2,unexpected_worker(result))
        },
        result=&mut channels => {
            botbook_daemon::lifecycle_log::emit(
                botbook_daemon::lifecycle_log::Component::ChannelSupervisor,
                botbook_daemon::lifecycle_log::Event::UnexpectedExit,
                botbook_daemon::lifecycle_log::Outcome::Unexpected,
                None,
            );
            (3,unexpected_worker(result))
        },
        result=&mut collaboration => {
            botbook_daemon::lifecycle_log::emit(
                botbook_daemon::lifecycle_log::Component::CollaborationWorker,
                botbook_daemon::lifecycle_log::Event::UnexpectedExit,
                botbook_daemon::lifecycle_log::Outcome::Unexpected,
                None,
            );
            (4,unexpected_worker(result))
        },
        result=&mut diagnostic_worker => {
            botbook_daemon::lifecycle_log::emit(
                botbook_daemon::lifecycle_log::Component::DiagnosticForwarder,
                botbook_daemon::lifecycle_log::Event::UnexpectedExit,
                botbook_daemon::lifecycle_log::Outcome::Unexpected,
                None,
            );
            (5,unexpected_worker(result))
        },
        result=shutdown_signal() => {
            botbook_daemon::lifecycle_log::emit(
                botbook_daemon::lifecycle_log::Component::Daemon,
                botbook_daemon::lifecycle_log::Event::Stopping,
                if result.is_ok() {
                    botbook_daemon::lifecycle_log::Outcome::Ok
                } else {
                    botbook_daemon::lifecycle_log::Outcome::Error
                },
                None,
            );
            (0,result.map_err(|_|Error::Storage))
        },
    };
    // This closes the submission gate, including handlers whose request body is still arriving.
    if let Err(error) = lifecycle.close_api() {
        outcome = Err(error);
    }
    let _ = stop.send(true);
    runtime_control.shutdown();
    let _ = tokio::task::spawn_blocking(botbook_drivers::k3s_cli_sandbox::stop_sandboxes).await;
    // Authentication owns subprocesses too; close its start gate and join before releasing DATA_DIR.
    let authentication = tokio::task::spawn_blocking(move || connections.shutdown()).await;
    if !matches!(authentication, Ok(Ok(()))) && outcome.is_ok() {
        outcome = Err(Error::Storage);
    }
    if finished != 2
        && let Err(error) = join_worker_logged(
            botbook_daemon::lifecycle_log::Component::TaskWorker,
            worker.await,
        )
        && outcome.is_ok()
    {
        outcome = Err(error);
    }
    if finished != 3
        && let Err(error) = join_worker_logged(
            botbook_daemon::lifecycle_log::Component::ChannelSupervisor,
            channels.await,
        )
        && outcome.is_ok()
    {
        outcome = Err(error);
    }
    if finished != 4
        && let Err(error) = join_worker_logged(
            botbook_daemon::lifecycle_log::Component::CollaborationWorker,
            collaboration.await,
        )
        && outcome.is_ok()
    {
        outcome = Err(error);
    }
    if finished != 5
        && let Err(error) = join_worker_logged(
            botbook_daemon::lifecycle_log::Component::DiagnosticForwarder,
            diagnostic_worker.await,
        )
        && outcome.is_ok()
    {
        outcome = Err(error);
    }
    if finished != 1 {
        // Only HTTP connection drainage is bounded; no background mutator is abandoned.
        let server_result = tokio::time::timeout(Duration::from_secs(5), server).await;
        botbook_daemon::lifecycle_log::emit(
            botbook_daemon::lifecycle_log::Component::HttpServer,
            botbook_daemon::lifecycle_log::Event::Stopped,
            if matches!(&server_result, Ok(Ok(()))) {
                botbook_daemon::lifecycle_log::Outcome::Ok
            } else {
                botbook_daemon::lifecycle_log::Outcome::Error
            },
            None,
        );
        if let Ok(Err(_)) = server_result
            && outcome.is_ok()
        {
            outcome = Err(Error::Storage);
        }
    }
    while lifecycle.pending_api_operations()? != 0 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    if outcome.is_ok() {
        lifecycle.diagnostics().record(
            DiagnosticKind::DaemonStopped,
            Severity::Info,
            None,
            Some(org),
            None,
        );
    }
    botbook_daemon::lifecycle_log::emit(
        botbook_daemon::lifecycle_log::Component::Daemon,
        botbook_daemon::lifecycle_log::Event::Stopped,
        if outcome.is_ok() {
            botbook_daemon::lifecycle_log::Outcome::Ok
        } else {
            botbook_daemon::lifecycle_log::Outcome::Error
        },
        None,
    );
    outcome?;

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

fn join_worker(
    result: std::result::Result<botbook_core::Result<()>, tokio::task::JoinError>,
) -> botbook_core::Result<()> {
    result.map_err(|_| Error::Storage)?
}
fn join_worker_logged(
    component: botbook_daemon::lifecycle_log::Component,
    result: std::result::Result<botbook_core::Result<()>, tokio::task::JoinError>,
) -> botbook_core::Result<()> {
    let result = join_worker(result);
    botbook_daemon::lifecycle_log::emit(
        component,
        botbook_daemon::lifecycle_log::Event::Stopped,
        if result.is_ok() {
            botbook_daemon::lifecycle_log::Outcome::Ok
        } else {
            botbook_daemon::lifecycle_log::Outcome::Error
        },
        None,
    );
    result
}
fn unexpected_worker(
    result: std::result::Result<botbook_core::Result<()>, tokio::task::JoinError>,
) -> botbook_core::Result<()> {
    match join_worker(result) {
        Ok(()) => Err(Error::Storage),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod web_log_tests {
    #[test]
    fn the_server_log_names_hosts_without_paths_or_queries() {
        assert_eq!(
            super::web_summary("WebFetch: https://user@e.test/secret?q=private").as_deref(),
            Some("WebFetch e.test")
        );
        assert_eq!(
            super::web_summary("WebSearch: private words").as_deref(),
            Some("WebSearch")
        );
        assert_eq!(super::web_summary("Read: notes.md"), None);
    }
}
