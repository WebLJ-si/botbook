//! Letta agent-memory servers and who may use them. The API key is write-only: no type here
//! carries it, and the runtime memory calls to a Letta server are not built yet.
use crate::{Error, Result, Uuid};
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LettaAccess {
    Read,
    ReadWrite,
}
impl LettaAccess {
    pub fn key(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::ReadWrite => "read_write",
        }
    }
    pub fn from_key(value: &str) -> Result<Self> {
        match value {
            "read" => Ok(Self::Read),
            "read_write" => Ok(Self::ReadWrite),
            _ => Err(Error::Storage),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LettaSubject {
    Agent,
    Department,
}
impl LettaSubject {
    pub fn key(self) -> &'static str {
        match self {
            Self::Agent => "agent",
            Self::Department => "department",
        }
    }
    pub fn from_key(value: &str) -> Result<Self> {
        match value {
            "agent" => Ok(Self::Agent),
            "department" => Ok(Self::Department),
            _ => Err(Error::Storage),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct LettaServerView {
    pub id: Uuid,
    pub name: String,
    pub base_url: String,
    pub has_key: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct LettaLink {
    pub server_id: Uuid,
    pub subject: LettaSubject,
    pub subject_id: Uuid,
    pub access: LettaAccess,
}

/// One server for one subject, as written by "set links".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LettaLinkInput {
    pub server_id: Uuid,
    pub access: LettaAccess,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct LettaOverview {
    pub servers: Vec<LettaServerView>,
    pub links: Vec<LettaLink>,
}

/// What a runner may know about a server an agent can use. Never the key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct LettaEffectiveServer {
    pub server_id: Uuid,
    pub name: String,
    pub base_url: String,
    pub access: LettaAccess,
}

pub fn validate_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.len() > 100 || name.chars().any(char::is_control) {
        return Err(Error::InvalidInput);
    }
    Ok(name.to_owned())
}

/// https for any host; http only for localhost, a name without dots, `.local`, or a loopback,
/// private or link-local address. Pure: no lookup is made, so a name is judged by its spelling.
pub fn validate_base_url(raw: &str) -> Result<String> {
    let raw = raw.trim();
    if raw.is_empty()
        || raw.len() > 2048
        || raw
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
        || raw.contains('\\')
    {
        return Err(Error::InvalidInput);
    }
    let url = url::Url::parse(raw).map_err(|_| Error::InvalidInput)?;
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.port() == Some(0)
    {
        return Err(Error::InvalidInput);
    }
    let private = match url.host() {
        None => return Err(Error::InvalidInput),
        Some(url::Host::Ipv4(a)) => is_private(IpAddr::V4(a)),
        Some(url::Host::Ipv6(a)) => is_private(IpAddr::V6(a)),
        Some(url::Host::Domain(d)) => {
            let d = d.trim_end_matches('.').to_ascii_lowercase();
            d == "localhost"
                || d.ends_with(".localhost")
                || d.ends_with(".local")
                || !d.contains('.')
        }
    };
    match url.scheme() {
        "https" => {}
        "http" if private => {}
        _ => return Err(Error::InvalidInput),
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

fn is_private(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(a) => a.is_loopback() || a.is_private() || a.is_link_local(),
        IpAddr::V6(a) => {
            a.is_loopback()
                || (a.segments()[0] & 0xfe00) == 0xfc00
                || (a.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

pub fn validate_key(key: &crate::Secret) -> Result<()> {
    let key = key.expose();
    if key.is_empty() || key.len() > 4096 || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Error::InvalidInput);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn base_urls_are_https_or_private_http() {
        for ok in [
            "https://letta.example.com",
            "https://letta.example.com/api/",
            "http://localhost:8283",
            "http://127.0.0.1:8283/",
            "http://192.168.1.5:8283",
            "http://10.0.0.2",
            "http://letta:8283",
            "http://[::1]:8283",
        ] {
            assert!(validate_base_url(ok).is_ok(), "{ok}");
        }
        for bad in [
            "http://letta.example.com",
            "http://8.8.8.8",
            "ftp://localhost",
            "https://user:pw@letta.example.com",
            "https://letta.example.com?x=1",
            "https://letta.example.com#x",
            "https://",
            "letta.example.com",
            "https://exa mple.com",
        ] {
            assert!(validate_base_url(bad).is_err(), "{bad}");
        }
    }
}
