use std::process::Command;

#[test]
fn fixed_probe_reports_verified_support_or_explicit_unavailability() {
    let output = Command::new(env!("CARGO_BIN_EXE_botbook-sandbox"))
        .arg("--probe")
        .env_clear()
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    match output.status.code() {
        Some(0) => assert_eq!(
            stdout.trim(),
            "{\"available\":true,\"reason\":\"sandbox_verified\"}"
        ),
        Some(2) => {
            assert_eq!(
                stdout.trim(),
                "{\"available\":false,\"reason\":\"sandbox_unavailable\"}"
            );
            eprintln!(
                "COULD NOT TEST enforcement: required sandbox kernel/platform support unavailable"
            );
        }
        _ => panic!(
            "fixed probe failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ),
    }
}

#[test]
fn arbitrary_commands_are_rejected_before_execution() {
    let output = Command::new(env!("CARGO_BIN_EXE_botbook-sandbox"))
        .args(["--", "/bin/sh", "-c", "exit 99"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stderr).unwrap().trim(),
        "invalid_input"
    );
}
