//! The optional desktop and model containers get only their own folder, and a desktop never
//! starts without a sign-in. Commented-out optional blocks are checked too.

const FILES: [&str; 3] = [
    include_str!("../../../compose.desktops.yaml"),
    include_str!("../../../compose.local-models.yaml"),
    include_str!("../../../compose.truenas.yaml"),
];

/// Lines of one service, with an optional block read as if it were uncommented.
fn service(file: &str, name: &str) -> Vec<String> {
    let lines: Vec<String> = file
        .lines()
        .map(|line| match line.strip_prefix("  # ") {
            Some(rest) if rest.starts_with("  ") || rest == format!("{name}:") => {
                format!("  {rest}")
            }
            _ => line.to_owned(),
        })
        .collect();
    let header = format!("  {name}:");
    let Some(start) = lines.iter().position(|line| *line == header) else {
        return Vec::new();
    };
    lines[start + 1..]
        .iter()
        .take_while(|line| line.is_empty() || line.starts_with("   "))
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.starts_with('#'))
        .collect()
}

#[test]
fn optional_containers_never_get_the_whole_data_folder() {
    let mut found = 0;
    for file in FILES {
        for name in ["desktop-main", "local-models"] {
            let lines = service(file, name);
            if lines.is_empty() {
                continue;
            }
            found += 1;
            for line in &lines {
                let whole = line == "target: /data"
                    || (line.starts_with("- ")
                        && (line.ends_with("botbook-data:/data") || line.ends_with("}:/data")));
                assert!(!whole, "{name} mounts the whole data folder: {line}");
            }
            if name == "desktop-main" {
                assert!(
                    lines
                        .iter()
                        .any(|l| l.starts_with("PASSWORD: ${") && l.contains(":?"))
                );
                assert!(
                    lines
                        .iter()
                        .any(|l| l.contains("${BOTBOOK_DESKTOP_BIND:-127.0.0.1}:"))
                );
            } else {
                assert!(
                    lines
                        .iter()
                        .any(|l| l.starts_with("image:") && l.contains("@sha256:"))
                );
                assert!(lines.iter().any(|l| l.starts_with("user:")));
            }
        }
    }
    assert_eq!(found, 4);
}
