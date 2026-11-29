//! Opt-in Docker virtual desktop container manager (off by default unless `BOTBOOK_DESKTOP_RUNNER_ENABLED=1`).
//! Strictly scoped to `botbook-desktop-*` containers with loopback-only web desktop ports and resource caps.
use botbook_core::{Error, Result};
use serde::Serialize;
use std::process::Command;

const ENV_ENABLED: &str = "BOTBOOK_DESKTOP_RUNNER_ENABLED";
const DESKTOP_IMAGE: &str = "lscr.io/linuxserver/webtop:ubuntu-xfce";
const PREFIX: &str = "botbook-desktop-";

#[derive(Debug, Clone, Serialize)]
pub struct DesktopContainerInfo {
    pub name: String,
    pub state: String,
    pub status: String,
    pub cpu_percent: String,
    pub mem_usage: String,
    pub mem_percent: String,
    pub net_io: String,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DesktopContainersStatus {
    pub enabled: bool,
    pub docker_reachable: bool,
    pub containers: Vec<DesktopContainerInfo>,
}

pub fn is_enabled() -> bool {
    std::env::var(ENV_ENABLED)
        .map(|v| matches!(v.trim(), "1" | "true" | "yes"))
        .unwrap_or(false)
}

pub fn valid_container_name(name: &str) -> bool {
    name.starts_with(PREFIX)
        && name.len() > PREFIX.len()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn slugify(label: &str) -> Result<String> {
    let slug: String = label
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let trimmed = slug.trim_matches('-');
    if trimmed.is_empty() || trimmed.len() > 40 {
        return Err(Error::InvalidInput);
    }
    Ok(format!("{PREFIX}{trimmed}"))
}

fn parse_loopback_port(ports: &str) -> Option<String> {
    // Matches "127.0.0.1:3001->3000/tcp"
    for part in ports.split(',') {
        let trimmed = part.trim();
        if let Some(rest) = trimmed.strip_prefix("127.0.0.1:")
            && let Some((host_port, _)) = rest.split_once("->")
            && host_port.chars().all(|c| c.is_ascii_digit())
            && !host_port.is_empty()
        {
            return Some(format!("http://127.0.0.1:{host_port}"));
        }
    }
    None
}

pub fn list() -> DesktopContainersStatus {
    if !is_enabled() {
        return DesktopContainersStatus {
            enabled: false,
            docker_reachable: false,
            containers: Vec::new(),
        };
    }
    let ps = Command::new("docker")
        .args([
            "ps",
            "-a",
            "--filter",
            "name=^/botbook-desktop-",
            "--format",
            "{{.Names}}\t{{.State}}\t{{.Status}}\t{{.Ports}}",
        ])
        .output();
    let Ok(ps_out) = ps else {
        return DesktopContainersStatus {
            enabled: true,
            docker_reachable: false,
            containers: Vec::new(),
        };
    };
    if !ps_out.status.success() {
        return DesktopContainersStatus {
            enabled: true,
            docker_reachable: false,
            containers: Vec::new(),
        };
    }

    // Gather live CPU/RAM/Net stats for running desktop containers
    let mut stats_map =
        std::collections::HashMap::<String, (String, String, String, String)>::new();
    if let Ok(st_out) = Command::new("docker")
        .args([
            "stats",
            "--no-stream",
            "--format",
            "{{.Name}}\t{{.CPUPerc}}\t{{.MemUsage}}\t{{.MemPerc}}\t{{.NetIO}}",
        ])
        .output()
        && st_out.status.success()
    {
        for line in String::from_utf8_lossy(&st_out.stdout).lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() >= 5 && cols[0].starts_with(PREFIX) {
                stats_map.insert(
                    cols[0].to_owned(),
                    (
                        cols[1].to_owned(),
                        cols[2].to_owned(),
                        cols[3].to_owned(),
                        cols[4].to_owned(),
                    ),
                );
            }
        }
    }

    let mut containers = Vec::new();
    for line in String::from_utf8_lossy(&ps_out.stdout).lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 4 || !valid_container_name(cols[0]) {
            continue;
        }
        let (cpu_percent, mem_usage, mem_percent, net_io) =
            stats_map.remove(cols[0]).unwrap_or_else(|| {
                (
                    "0.00%".into(),
                    "0B / 0B".into(),
                    "0.00%".into(),
                    "0B / 0B".into(),
                )
            });
        containers.push(DesktopContainerInfo {
            name: cols[0].to_owned(),
            state: cols[1].to_owned(),
            status: cols[2].to_owned(),
            cpu_percent,
            mem_usage,
            mem_percent,
            net_io,
            url: parse_loopback_port(cols[3]),
        });
    }

    DesktopContainersStatus {
        enabled: true,
        docker_reachable: true,
        containers,
    }
}

pub fn create(label: &str, cpus: u8, memory_mb: u32, port: u16) -> Result<String> {
    if !is_enabled() {
        return Err(Error::DriverUnavailable);
    }
    if !(1..=16).contains(&cpus) || !(512..=32768).contains(&memory_mb) || port < 1024 {
        return Err(Error::InvalidInput);
    }
    let name = slugify(label)?;
    let out = Command::new("docker")
        .args([
            "run",
            "-d",
            "--name",
            &name,
            "--cpus",
            &cpus.to_string(),
            "--memory",
            &format!("{memory_mb}m"),
            "--security-opt",
            "no-new-privileges:true",
            "-p",
            &format!("127.0.0.1:{port}:3000"),
            "-e",
            "PUID=1000",
            "-e",
            "PGID=1000",
            "-e",
            "TZ=Europe/Ljubljana",
            DESKTOP_IMAGE,
        ])
        .output()
        .map_err(|_| Error::DriverUnavailable)?;
    if !out.status.success() {
        return Err(Error::DriverUnavailable);
    }
    Ok(name)
}

pub fn control(name: &str, action: &str) -> Result<()> {
    if !is_enabled() {
        return Err(Error::DriverUnavailable);
    }
    if !valid_container_name(name) {
        return Err(Error::InvalidInput);
    }
    let args: &[&str] = match action {
        "start" => &["start", name],
        "stop" => &["stop", name],
        "remove" => &["rm", "-f", name],
        _ => return Err(Error::InvalidInput),
    };
    let out = Command::new("docker")
        .args(args)
        .output()
        .map_err(|_| Error::DriverUnavailable)?;
    if !out.status.success() {
        return Err(Error::DriverUnavailable);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn container_names_are_strictly_scoped_to_botbook_desktop_prefix() {
        assert!(valid_container_name("botbook-desktop-razvoj"));
        assert!(!valid_container_name("postgres"));
        assert!(!valid_container_name("botbook-desktop-"));
        assert!(!valid_container_name("botbook-desktop-a;rm -rf /"));
        assert_eq!(
            parse_loopback_port("127.0.0.1:3001->3000/tcp"),
            Some("http://127.0.0.1:3001".into())
        );
        assert_eq!(parse_loopback_port("0.0.0.0:3001->3000/tcp"), None);
    }
}
