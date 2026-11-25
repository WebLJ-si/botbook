use botbook_sandbox::{
    SandboxError, check_acp_executable, launch, parse_launch, probe, probe_child,
};

fn main() {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let result = match arguments.as_slice() {
        [mode] if mode == "--probe" => probe().map(|()| {
            println!("{{\"available\":true,\"reason\":\"sandbox_verified\"}}");
        }),
        [mode] if mode == "--probe-acp" => check_acp_executable().map(|()| {
            println!("{{\"available\":true,\"reason\":\"trusted_agent_present\"}}");
        }),
        [mode, root] if mode == "--probe-child" => probe_child(std::path::Path::new(root)),
        _ => parse_launch(&arguments).and_then(launch),
    };
    if let Err(error) = result {
        // Stable machine error codes only; never expose argv, environment, paths, or credentials.
        if arguments.as_slice() == [std::ffi::OsString::from("--probe")]
            || arguments.as_slice() == [std::ffi::OsString::from("--probe-acp")]
        {
            println!("{{\"available\":false,\"reason\":\"{error}\"}}");
        } else {
            eprintln!("{error}");
        }
        std::process::exit(if matches!(error, SandboxError::Unavailable) {
            2
        } else {
            1
        });
    }
}
