use botbook_core::{Error, Role, Scope, Secret, Uuid};
use botbook_daemon::{lock, primary_org, store};
use std::{
    io::{self, BufRead, Write},
    str::FromStr,
};

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
fn secret_line() -> Result<Secret, Error> {
    let mut line = String::new();
    // Bounded input, and never include it in an error or Debug output.
    use std::io::Read;
    io::stdin()
        .lock()
        .take(1025)
        .read_line(&mut line)
        .map_err(|_| Error::InvalidInput)?;
    if line.len() > 1024 {
        return Err(Error::InvalidInput);
    }
    Ok(Secret::new(line.trim_end_matches(['\r', '\n']).to_owned()))
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "--help") || args.is_empty() {
        println!(
            "serverctl init <organization> <owner> (password on stdin)\nserverctl profile-paths <id> (admin token on stdin)\nserverctl verify-audit\nserverctl backup\nserverctl add-user <name> <role> <scope> (admin token, then password on stdin)\nserverctl openapi"
        );
        return Ok(());
    }
    if args.as_slice() == ["openapi"] {
        println!("{}", botbook_api::openapi());
        return Ok(());
    }
    let store = store()?;
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["init", name, owner] => {
            let _lock = lock(&store)?;
            let config = store.root().join("organization.json");
            if config.exists() {
                return Err(Error::Conflict.into());
            }
            let password = secret_line()?;
            let (org, token) = store.bootstrap(name, owner, &password)?;
            let value = serde_json::to_vec(&org)?;
            // create_new prevents replacement, even if another local initializer races us.
            let mut options = std::fs::OpenOptions::new();
            options.create_new(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(config)?;
            file.write_all(&value)?;
            file.sync_all()?;
            // Deliberate one-time credential delivery to the calling administrator, not a log.
            println!(
                "{}",
                serde_json::json!({"organization_id":org,"token":token.expose(),"driver":"mock"})
            );
        }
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
