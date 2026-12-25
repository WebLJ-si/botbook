use botbook_core::{Error, Event, Role, Scope, Secret, Uuid, task_list::TaskStateFilter};
use botbook_daemon::{initialize, primary_org, store, wizard};
use std::{
    io::{self, BufRead, IsTerminal},
    str::FromStr,
};

fn main() {
    if let Err(error) = run() {
        if let Ok(store) = store() {
            store.diagnostics().record(
                botbook_core::diagnostics::DiagnosticKind::CommandFailure,
                botbook_core::diagnostics::Severity::Warning,
                error.downcast_ref::<Error>(),
                primary_org(&store).ok(),
                None,
            );
        }
        eprintln!("{error}");
        std::process::exit(1);
    }
}
fn secret_line() -> Result<Secret, Error> {
    // Typed on a terminal: read without echo, as the wizard does.
    if io::stdin().is_terminal() {
        let value = rpassword::read_password().map_err(|_| Error::InvalidInput)?;
        return Ok(Secret::new(value));
    }
    secret_from(&mut io::stdin().lock())
}

/// Piped input: one bounded line, never included in an error or Debug output.
fn secret_from<R: BufRead>(input: &mut R) -> Result<Secret, Error> {
    let mut line = String::new();
    std::io::Read::take(input, 1025)
        .read_line(&mut line)
        .map_err(|_| Error::InvalidInput)?;
    if line.len() > 1024 {
        return Err(Error::InvalidInput);
    }
    Ok(Secret::new(line.trim_end_matches(['\r', '\n']).to_owned()))
}

/// UTC date and time from unix milliseconds, so the output needs no time library.
fn utc(ms: u64) -> String {
    let (days, secs) = ((ms / 1000 / 86400) as i64, ms / 1000 % 86400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

/// What to paste into a bug report: a count per kind of problem, then the newest raw lines.
/// The journal holds identifiers, routes and statuses only, never credentials or message text.
fn print_errors(store: &botbook_store::Store, count: usize) {
    let lines = botbook_core::log::read_journal(store.root(), 2000);
    let mut groups: std::collections::BTreeMap<String, (u64, u64)> = Default::default();
    for line in &lines {
        let Ok(record) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let field = |name: &str| match &record[name] {
            serde_json::Value::Null => String::new(),
            serde_json::Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        let what = [
            "event",
            "component",
            "method",
            "route",
            "status",
            "error",
            "outcome",
            "location",
        ]
        .iter()
        .map(|name| field(name))
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
        let at = record["timestamp_unix_ms"].as_u64().unwrap_or(0);
        let entry = groups.entry(what).or_default();
        entry.0 += 1;
        entry.1 = entry.1.max(at);
    }
    println!(
        "botbook errors: {} kept, newest last (file: {})",
        lines.len(),
        botbook_core::log::journal_path(store.root()).display()
    );
    if lines.is_empty() {
        println!("nothing to report");
        return;
    }
    let mut ranked: Vec<_> = groups.into_iter().collect();
    ranked.sort_by_key(|(_, (_, last))| std::cmp::Reverse(*last));
    println!("\nsummary (count, last seen, what):");
    for (what, (times, last)) in ranked.iter().take(15) {
        println!("{times:>5}  {}  {what}", utc(*last));
    }
    println!("\nlast {count} events:");
    for line in lines.iter().skip(lines.len().saturating_sub(count)) {
        println!("{line}");
    }
}

#[derive(Debug, Clone, Copy)]
struct TaskListOptions {
    before: Option<i64>,
    state: Option<TaskStateFilter>,
    limit: u16,
}

fn script_event(event: Event) -> (serde_json::Value, bool) {
    botbook_daemon::mcp_stdio::format_bounded_event(event)
}

fn parse_task_list_options(args: &[&str]) -> Result<TaskListOptions, Error> {
    let mut options = TaskListOptions {
        before: None,
        state: None,
        limit: 50,
    };
    let (mut before_seen, mut state_seen, mut limit_seen) = (false, false, false);
    let mut index = 0;
    while index < args.len() {
        let value = args.get(index + 1).ok_or(Error::InvalidInput)?;
        match args[index] {
            "--before" if !before_seen => {
                let cursor = value.parse::<i64>().map_err(|_| Error::InvalidInput)?;
                if cursor <= 0 {
                    return Err(Error::InvalidInput);
                }
                options.before = Some(cursor);
                before_seen = true;
            }
            "--state" if !state_seen => {
                options.state = Some(match *value {
                    "awaiting_approval" => TaskStateFilter::AwaitingApproval,
                    "waiting_bus" => TaskStateFilter::WaitingBus,
                    "waiting_question" => TaskStateFilter::WaitingQuestion,
                    "queued" => TaskStateFilter::Queued,
                    "running" => TaskStateFilter::Running,
                    "completed" => TaskStateFilter::Completed,
                    "failed" => TaskStateFilter::Failed,
                    _ => return Err(Error::InvalidInput),
                });
                state_seen = true;
            }
            "--limit" if !limit_seen => {
                let limit = value.parse::<u16>().map_err(|_| Error::InvalidInput)?;
                if !(1..=100).contains(&limit) {
                    return Err(Error::InvalidInput);
                }
                options.limit = limit;
                limit_seen = true;
            }
            _ => return Err(Error::InvalidInput),
        }
        index += 2;
    }
    Ok(options)
}

fn parse_task_event_options(args: &[&str]) -> Result<i64, Error> {
    if args.is_empty() {
        return Ok(0);
    }
    if args.len() != 2 || args[0] != "--after" {
        return Err(Error::InvalidInput);
    }
    let after = args[1].parse::<i64>().map_err(|_| Error::InvalidInput)?;
    if after < 0 {
        return Err(Error::InvalidInput);
    }
    Ok(after)
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        println!("{}", wizard::help_text("en")?);
        return Ok(());
    }
    if args.first().is_some_and(|arg| arg == "--help") {
        if args.len() > 2 {
            return Err(Error::InvalidInput.into());
        }
        let language = match args.get(1).map(String::as_str) {
            None | Some("en") => "en",
            Some("sl") => "sl",
            _ => return Err(Error::InvalidInput.into()),
        };
        println!("{}", wizard::help_text(language)?);
        return Ok(());
    }
    if args.as_slice() == ["openapi"] {
        println!("{}", botbook_api::openapi());
        return Ok(());
    }
    let store = store()?;
    botbook_daemon::install_panic_diagnostics(&store);
    if args.first().is_some_and(|arg| arg == "tasks") {
        let values = args[1..].iter().map(String::as_str).collect::<Vec<_>>();
        let options = parse_task_list_options(&values)?;
        let token = secret_line()?;
        let org = store.open(primary_org(&store)?)?;
        let actor = org.authenticate(&token)?;
        let page = org.list_tasks(&actor, options.before, options.state, options.limit)?;
        println!("{}", serde_json::to_string(&page)?);
        return Ok(());
    }
    if args.first().is_some_and(|arg| arg == "task-events") {
        let task_id = args.get(1).ok_or(Error::InvalidInput)?.parse::<Uuid>()?;
        let values = args[2..].iter().map(String::as_str).collect::<Vec<_>>();
        let after = parse_task_event_options(&values)?;
        let token = secret_line()?;
        let org = store.open(primary_org(&store)?)?;
        let actor = org.authenticate(&token)?;
        let events = org.events(&actor, task_id, after)?;
        let next_after = events.last().map(|event| event.id);
        let events = events.into_iter().map(script_event).collect::<Vec<_>>();
        let data_truncated = events.iter().any(|(_, truncated)| *truncated);
        let events = events
            .into_iter()
            .map(|(event, _)| event)
            .collect::<Vec<_>>();
        println!(
            "{}",
            serde_json::to_string(&serde_json::json!({
                "events": events,
                "next_after": next_after,
                "data_truncated": data_truncated,
            }))?
        );
        return Ok(());
    }
    if args.first().is_some_and(|arg| arg == "mcp-stdio") {
        let values = args[1..].iter().map(String::as_str).collect::<Vec<_>>();
        let options = botbook_daemon::mcp_stdio::parse_cli_options(&values)?;
        let env_token = std::env::var_os("BOTBOOK_MCP_TOKEN")
            .map(|raw| {
                raw.into_string()
                    .map(Secret::new)
                    .map_err(|_| Error::InvalidInput)
            })
            .transpose()?;
        let stdin = io::stdin();
        let stdout = io::stdout();
        let mut reader = stdin.lock();
        let mut writer = stdout.lock();
        botbook_daemon::mcp_stdio::run_stdio(&store, options, env_token, &mut reader, &mut writer)?;
        return Ok(());
    }
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["diagnostic-event", "gateway_failure"] => {
            store.diagnostics().record(
                botbook_core::diagnostics::DiagnosticKind::GatewayFailure,
                botbook_core::diagnostics::Severity::Error,
                None,
                primary_org(&store).ok(),
                None,
            );
        }
        ["init", name, owner] => {
            let password = secret_line()?;
            let (org, token) = initialize(&store, name, owner, &password)?;
            // Deliberate one-time credential delivery to the calling administrator, not a log.
            println!(
                "{}",
                serde_json::json!({"organization_id":org,"token":token.expose(),"driver":"mock"})
            );
        }
        ["wizard"] | ["wizard", "en"] => wizard::run(&store, "en")
            .map_err(|error| io::Error::other(wizard::error_text("en", &error)))?,
        ["wizard", "sl"] => wizard::run(&store, "sl")
            .map_err(|error| io::Error::other(wizard::error_text("sl", &error)))?,
        ["profile-paths", id] => {
            let token = secret_line()?;
            let org = store.open(primary_org(&store)?)?;
            let actor = org.authenticate(&token)?;
            let paths = org.profile_paths(&actor, Uuid::parse_str(id)?)?;
            println!(
                "{}",
                serde_json::json!({"home":paths.home,"config":paths.config,"workspace":paths.workspace})
            );
        }
        ["errors"] => print_errors(&store, 20),
        ["errors", count] => print_errors(&store, count.parse().map_err(|_| Error::InvalidInput)?),
        ["verify-audit"] => {
            let org = store.open(primary_org(&store)?)?;
            println!("audit_ok records={}", org.verify_audit()?);
        }
        ["backup"] => {
            let org = store.open(primary_org(&store)?)?;
            let path = store
                .root()
                .join(format!("backup-{}.sqlite", Uuid::new_v4()));
            org.backup(&path)?;
            println!("{}", path.display());
        }
        ["add-user", name, role, scope] => {
            let token = secret_line()?;
            let password = secret_line()?;
            let mut org = store.open(primary_org(&store)?)?;
            let actor = org.authenticate(&token)?;
            let role = Role::from_str(role)?;
            let scope = match *scope {
                "read" => Scope::Read,
                "write" => Scope::Write,
                "admin" => Scope::Admin,
                _ => return Err(Error::InvalidInput.into()),
            };
            let token = org.create_user(&actor, name, &password, role, scope)?;
            println!("{}", serde_json::json!({"token":token.expose()}));
        }
        _ => return Err(Error::InvalidInput.into()),
    }
    Ok(())
}

#[cfg(test)]
mod script_cli_tests {
    use super::*;

    #[test]
    fn unix_milliseconds_become_utc_text() {
        assert_eq!(utc(0), "1970-01-01 00:00:00Z");
        assert_eq!(utc(1_796_223_997_836), "2026-12-02 15:06:37Z");
    }
    const MAX_SCRIPT_EVENT_DATA_BYTES: usize = botbook_daemon::mcp_stdio::MAX_MCP_EVENT_DATA_BYTES;

    #[test]
    fn task_list_cli_options_are_bounded_and_strict() {
        let defaults = parse_task_list_options(&[]).unwrap();
        assert_eq!(defaults.before, None);
        assert!(defaults.state.is_none());
        assert_eq!(defaults.limit, 50);

        let options = parse_task_list_options(&[
            "--state",
            "waiting_question",
            "--before",
            "42",
            "--limit",
            "100",
        ])
        .unwrap();
        assert_eq!(options.before, Some(42));
        assert!(matches!(
            options.state,
            Some(TaskStateFilter::WaitingQuestion)
        ));
        assert_eq!(options.limit, 100);

        for state in [
            "awaiting_approval",
            "waiting_bus",
            "waiting_question",
            "queued",
            "running",
            "completed",
            "failed",
        ] {
            assert!(parse_task_list_options(&["--state", state]).is_ok());
        }

        for args in [
            &["--limit", "0"][..],
            &["--limit", "101"][..],
            &["--before", "0"][..],
            &["--before", "-1"][..],
            &["--before", "1", "--before", "2"][..],
            &["--state", "unknown"][..],
            &["--state", "queued", "--state", "running"][..],
            &["--limit", "10", "--limit", "20"][..],
            &["--unknown", "value"][..],
            &["--limit"][..],
        ] {
            assert!(parse_task_list_options(args).is_err(), "accepted {args:?}");
        }
    }

    #[test]
    fn task_event_cli_cursor_is_nonnegative_and_strict() {
        assert_eq!(parse_task_event_options(&[]).unwrap(), 0);
        assert_eq!(parse_task_event_options(&["--after", "12"]).unwrap(), 12);
        for args in [
            &["--after", "-1"][..],
            &["--after", "x"][..],
            &["--after", "1", "extra"][..],
            &["--unknown", "1"][..],
        ] {
            assert!(parse_task_event_options(args).is_err(), "accepted {args:?}");
        }
    }

    #[test]
    fn piped_secret_line_is_trimmed_and_bounded() {
        let secret = secret_from(&mut "pw-1\r\n".as_bytes()).unwrap();
        assert_eq!(secret.expose(), "pw-1");
        let too_long = format!("{}\n", "a".repeat(1025));
        assert!(secret_from(&mut too_long.as_bytes()).is_err());
    }

    #[test]
    fn script_commands_are_documented_in_both_help_catalogs() {
        for language in ["en", "sl"] {
            let help = wizard::help_text(language).unwrap();
            assert!(help.contains("serverctl tasks"));
            assert!(help.contains("serverctl task-events"));
        }
    }

    #[test]
    fn event_data_truncation_is_bounded_and_preserves_utf8() {
        let event = Event {
            id: 1,
            task_id: Uuid::new_v4(),
            kind: "answer".to_owned(),
            data: format!("{}🙂", "a".repeat(MAX_SCRIPT_EVENT_DATA_BYTES - 1)),
        };
        let (bounded, truncated) = script_event(event);
        let data = bounded["data"].as_str().unwrap();
        assert!(truncated);
        assert!(bounded["data_truncated"].as_bool().unwrap());
        assert!(data.len() <= MAX_SCRIPT_EVENT_DATA_BYTES);
        assert!(data.is_char_boundary(data.len()));
        assert!(!data.ends_with('🙂'));

        let (small, truncated) = script_event(Event {
            id: 2,
            task_id: Uuid::new_v4(),
            kind: "running".to_owned(),
            data: "ok🙂".to_owned(),
        });
        assert!(!truncated);
        assert!(!small["data_truncated"].as_bool().unwrap());
        assert_eq!(small["data"], "ok🙂");
    }
}
