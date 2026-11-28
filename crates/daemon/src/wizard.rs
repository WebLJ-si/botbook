//! Local first-run setup with injectable bounded input and explicit credential delivery.
use botbook_core::{DriverKind, Error, Result, Secret, Uuid};
use botbook_store::Store;
use std::io::{self, BufRead, IsTerminal, Read, Write};

struct Catalog(serde_json::Value);

impl Catalog {
    fn load(language: &str) -> Result<Self> {
        let source = match language {
            "en" => include_str!("../../../i18n/en.json"),
            "sl" => include_str!("../../../i18n/sl.json"),
            _ => return Err(Error::InvalidInput),
        };
        serde_json::from_str(source)
            .map(Self)
            .map_err(|_| Error::Storage)
    }

    fn text(&self, key: &str) -> Result<&str> {
        self.0
            .get(key)
            .and_then(|value| value.as_str())
            .ok_or(Error::Storage)
    }
}

/// Translate typed errors without including input, credential values, or OS error details.
pub fn error_text(language: &str, error: &Error) -> String {
    let language = if language == "sl" { "sl" } else { "en" };
    match Catalog::load(language)
        .and_then(|catalog| Ok(catalog.text(&error.to_string())?.to_owned()))
    {
        Ok(message) => message,
        // A malformed embedded catalog is an internal error; never format user data.
        Err(_) => Error::Storage.to_string(),
    }
}

pub fn help_text(language: &str) -> Result<String> {
    let catalog = Catalog::load(language)?;
    Ok(format!(
        "{}\n{}",
        catalog.text("wizard_help")?,
        catalog.text("serverctl_help")?
    ))
}

pub fn run(store: &Store, language: &str) -> Result<()> {
    let stdin = io::stdin();
    let terminal = stdin.is_terminal();
    let stdout = io::stdout();
    run_interaction(
        store,
        language,
        &mut stdin.lock(),
        &mut stdout.lock(),
        terminal,
    )
}

/// Piped input order: organization, owner, password, confirmation, driver (empty means mock).
/// Passwords supplied through this reader are consumed without echoing them to output.
pub fn run_with_input<R: BufRead, W: Write>(
    store: &Store,
    language: &str,
    input: &mut R,
    output: &mut W,
) -> Result<()> {
    run_interaction(store, language, input, output, false)
}

fn line<R: BufRead>(input: &mut R, limit: usize) -> Result<String> {
    let mut value = String::new();
    let count = input
        .take((limit + 2) as u64)
        .read_line(&mut value)
        .map_err(|_| Error::InvalidInput)?;
    if count == 0 {
        return Err(Error::InvalidInput);
    }
    if value.ends_with('\n') {
        value.pop();
        if value.ends_with('\r') {
            value.pop();
        }
    }
    if value.len() > limit {
        return Err(Error::InvalidInput);
    }
    Ok(value)
}

fn prompt<W: Write>(output: &mut W, catalog: &Catalog, key: &str) -> Result<()> {
    write!(output, "{} ", catalog.text(key)?)
        .and_then(|_| output.flush())
        .map_err(|_| Error::Storage)
}

fn label(value: String) -> Result<String> {
    if value.trim().is_empty() || value.len() > 200 || value.chars().any(char::is_control) {
        return Err(Error::InvalidInput);
    }
    Ok(value.trim().to_owned())
}

fn password<R: BufRead>(input: &mut R, terminal: bool) -> Result<Secret> {
    let value = if terminal {
        rpassword::read_password().map_err(|_| Error::InvalidInput)?
    } else {
        line(input, 1024)?
    };
    let secret = Secret::new(value);
    if !(12..=1024).contains(&secret.expose().len()) {
        return Err(Error::InvalidInput);
    }
    Ok(secret)
}

fn run_interaction<R: BufRead, W: Write>(
    store: &Store,
    language: &str,
    input: &mut R,
    output: &mut W,
    terminal: bool,
) -> Result<()> {
    let catalog = Catalog::load(language)?;
    // Refuse before soliciting any credential when the server is already configured.
    match std::fs::symlink_metadata(store.root().join("organization.json")) {
        Ok(_) => return Err(Error::Conflict),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return Err(Error::Storage),
    }
    writeln!(output, "{}", catalog.text("wizard_intro")?).map_err(|_| Error::Storage)?;
    prompt(output, &catalog, "wizard_organization")?;
    let organization = label(line(input, 200)?)?;
    prompt(output, &catalog, "wizard_owner")?;
    let owner = label(line(input, 200)?)?;
    prompt(output, &catalog, "wizard_password")?;
    let password = password(input, terminal)?;
    prompt(output, &catalog, "wizard_confirm_password")?;
    let confirmation = self::password(input, terminal)?;
    if confirmation.expose() != password.expose() {
        return Err(Error::InvalidInput);
    }
    prompt(output, &catalog, "wizard_driver")?;
    let kind = match line(input, 20)?.trim() {
        "" | "mock" => DriverKind::Mock,
        "claude" => DriverKind::ClaudeCli,
        "codex" => DriverKind::CodexCli,
        "antigravity" | "agy" => DriverKind::AntigravityCli,
        _ => return Err(Error::InvalidInput),
    };
    // All answers have been validated before the first organization/profile write.
    let (org, token) = crate::initialize(store, &organization, &owner, &password)?;
    let profile = configure_profile(store, org, &token, kind);
    let status = match (&profile, kind) {
        (Ok(_), DriverKind::Mock) => "wizard_mock_ready",
        (Ok(_), _) => "wizard_cli_unavailable",
        (Err(_), _) => "wizard_profile_failed",
    };
    writeln!(output, "\n{}", catalog.text(status)?).map_err(|_| Error::Storage)?;
    writeln!(output, "{}", catalog.text("wizard_secure_token")?).map_err(|_| Error::Storage)?;
    // This is the only intentional credential output, even if optional profile setup failed.
    let delivery = serde_json::json!({
        "organization_id": org,
        "token": token.expose(),
        "requested_driver": kind.key(),
        "profile_setup_complete": profile.is_ok(),
        "execution_available": profile.is_ok() && kind == DriverKind::Mock,
        "profile_id": profile.as_ref().ok(),
    });
    writeln!(output, "{delivery}")
        .and_then(|_| output.flush())
        .map_err(|_| Error::Storage)?;
    profile.map(|_| ())
}

fn configure_profile(store: &Store, org: Uuid, token: &Secret, kind: DriverKind) -> Result<Uuid> {
    let mut database = store.open(org)?;
    let actor = database.authenticate(token)?;
    let lead = database
        .agents(&actor)?
        .into_iter()
        .find(|agent| agent.name == "lead")
        .ok_or(Error::NotFound)?;
    let profile = if kind == DriverKind::Mock {
        lead.profile_id
    } else {
        let profile = database.create_profile(&actor, kind.key(), kind, false)?;
        // Preparing metadata never starts a provider or imports existing credentials.
        database.profile_paths(&actor, profile.id)?;
        database.rebind_agent(&actor, lead.id, profile.id)?;
        profile.id
    };
    database.profile_paths(&actor, profile)?;
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn delivery(output: &[u8]) -> serde_json::Value {
        let output = std::str::from_utf8(output).unwrap();
        serde_json::from_str(output.lines().last().unwrap()).unwrap()
    }

    #[test]
    fn default_mock_setup_delivers_one_token_and_refuses_reinitialization() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let mut output = Vec::new();
        run_with_input(
            &store,
            "en",
            &mut Cursor::new(b"Example\nowner\na private password\na private password\n\n"),
            &mut output,
        )
        .unwrap();
        let result = delivery(&output);
        assert_eq!(result["requested_driver"], "mock");
        assert_eq!(result["execution_available"], true);
        let org: Uuid = serde_json::from_value(result["organization_id"].clone()).unwrap();
        let token = Secret::new(result["token"].as_str().unwrap().to_owned());
        let database = store.open(org).unwrap();
        let actor = database.authenticate(&token).unwrap();
        assert_eq!(database.profiles(&actor).unwrap().len(), 1);
        assert!(database.verify_audit().is_ok());
        let text = String::from_utf8(output).unwrap();
        assert!(!text.contains("a private password"));
        assert_eq!(text.matches(token.expose()).count(), 1);
        let mut output = Vec::new();
        assert!(matches!(
            run_with_input(&store, "en", &mut Cursor::new([]), &mut output),
            Err(Error::Conflict)
        ));
        assert!(output.is_empty());
        assert_eq!(crate::primary_org(&store).unwrap(), org);
    }

    #[test]
    fn cli_choices_create_isolated_metadata_without_subscription_or_execution() {
        for (choice, kind) in [
            ("claude", DriverKind::ClaudeCli),
            ("codex", DriverKind::CodexCli),
            ("antigravity", DriverKind::AntigravityCli),
            ("agy", DriverKind::AntigravityCli),
        ] {
            let directory = tempfile::tempdir().unwrap();
            let store = Store::new(directory.path()).unwrap();
            let answers =
                format!("Example\nowner\na private password\na private password\n{choice}\n");
            let mut output = Vec::new();
            run_with_input(&store, "sl", &mut Cursor::new(answers), &mut output).unwrap();
            let result = delivery(&output);
            assert_eq!(result["execution_available"], false);
            let org = serde_json::from_value(result["organization_id"].clone()).unwrap();
            let database = store.open(org).unwrap();
            let actor = database
                .authenticate(&Secret::new(result["token"].as_str().unwrap().into()))
                .unwrap();
            let lead = database
                .agents(&actor)
                .unwrap()
                .into_iter()
                .find(|agent| agent.name == "lead")
                .unwrap();
            let profile = database.profile_for_worker(lead.profile_id).unwrap();
            assert_eq!(profile.kind, kind);
            assert!(!profile.subscription_opt_in);
            let paths = database.profile_paths(&actor, profile.id).unwrap();
            for path in [paths.home, paths.config, paths.workspace] {
                assert!(path.starts_with(directory.path()));
                assert_eq!(std::fs::read_dir(path).unwrap().count(), 0);
            }
            assert!(
                String::from_utf8(output).unwrap().contains(
                    Catalog::load("sl")
                        .unwrap()
                        .text("wizard_cli_unavailable")
                        .unwrap()
                )
            );
        }
    }

    #[test]
    fn invalid_or_truncated_answers_make_no_organization_writes() {
        for answers in [
            "Example\nowner\na private password\nanother password\nmock\n".into(),
            "Example\nowner\na private password\na private password\nunknown\n".into(),
            "Example\nowner\n".into(),
            format!(
                "{}\nowner\na private password\na private password\nmock\n",
                "x".repeat(201)
            ),
            format!("Example\nowner\n{}\n", "x".repeat(1025)),
        ] {
            let directory = tempfile::tempdir().unwrap();
            let store = Store::new(directory.path()).unwrap();
            assert!(matches!(
                run_with_input(&store, "en", &mut Cursor::new(answers), &mut Vec::new()),
                Err(Error::InvalidInput)
            ));
            assert!(!store.root().join("organization.json").exists());
            assert_eq!(
                std::fs::read_dir(store.root().join("organizations"))
                    .unwrap()
                    .count(),
                0
            );
        }
    }
}
