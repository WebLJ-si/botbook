//! Controlled experiment only. Not the production runner and not a complete network sandbox.
use landlock::{
    ABI, Access, AccessFs, AccessNet, CompatLevel, Compatible, PathBeneath, PathFd, Ruleset,
    RulesetAttr, RulesetCreatedAttr, RulesetStatus, Scope,
};
use std::{
    fs,
    io::ErrorKind,
    net::{SocketAddr, TcpStream},
    time::Duration,
};
fn main() {
    if let Err(error) = probe() {
        eprintln!("LANDLOCK_FAILED: {error}");
        std::process::exit(1);
    }
}
fn probe() -> Result<(), Box<dyn std::error::Error>> {
    let abi = ABI::V6;
    let mut ruleset = Ruleset::default()
        .set_compatibility(CompatLevel::HardRequirement)
        .handle_access(AccessFs::from_all(abi))?
        .handle_access(AccessNet::from_all(ABI::V4))?
        .scope(Scope::Signal | Scope::AbstractUnixSocket)?
        .create()?;
    for path in ["/usr", "/bin", "/lib", "/lib64", "/etc/ld.so.cache"] {
        if fs::exists(path)? {
            ruleset = ruleset.add_rule(PathBeneath::new(
                PathFd::new(path)?,
                AccessFs::from_read(abi),
            ))?;
        }
    }
    ruleset = ruleset.add_rule(PathBeneath::new(
        PathFd::new("/allowed")?,
        AccessFs::from_all(abi),
    ))?;
    let status = ruleset.restrict_self()?;
    if status.ruleset != RulesetStatus::FullyEnforced || !status.no_new_privs {
        return Err("restriction incomplete".into());
    }
    fs::write("/allowed/result", "allowed")?;
    assert_eq!(fs::read_to_string("/allowed/result")?, "allowed");
    assert_eq!(
        fs::read("/blocked/secret").unwrap_err().kind(),
        ErrorKind::PermissionDenied
    );
    assert_eq!(
        fs::write("/blocked/escape", "forbidden")
            .unwrap_err()
            .kind(),
        ErrorKind::PermissionDenied
    );
    assert_eq!(
        fs::read("/etc/passwd").unwrap_err().kind(),
        ErrorKind::PermissionDenied
    );
    let destination: SocketAddr = "127.0.0.1:9".parse()?;
    assert_eq!(
        TcpStream::connect_timeout(&destination, Duration::from_secs(1))
            .unwrap_err()
            .kind(),
        ErrorKind::PermissionDenied
    );
    let child=std::process::Command::new("/bin/sh").arg("-c").arg("test ! -r /blocked/secret && test ! -r /etc/passwd && printf inherited > /allowed/child").status()?;
    assert!(child.success());
    assert_eq!(fs::read_to_string("/allowed/child")?, "inherited");
    println!(
        "LANDLOCK_VERIFIED: filesystem allow/deny, inherited restrictions, TCP denial, no_new_privs; ABI6 fully enforced"
    );
    Ok(())
}
