//! Plugins for Claude Code and Codex, and who they are linked to. The server only stores a plain
//! reference (a marketplace or plugin id, or a git address). It never fetches or runs a plugin.
use crate::{Error, Result, Uuid};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

pub const MAX_PLUGINS: i64 = 128;
pub const MAX_PLUGIN_LINKS: usize = 256;
const MAX_SOURCE_BYTES: usize = 512;
const MAX_NOTE_BYTES: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PluginProvider {
    ClaudeCode,
    Codex,
}
impl PluginProvider {
    pub fn key(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude_code",
            Self::Codex => "codex",
        }
    }
    pub fn from_key(value: &str) -> Result<Self> {
        match value {
            "claude_code" => Ok(Self::ClaudeCode),
            "codex" => Ok(Self::Codex),
            _ => Err(Error::Storage),
        }
    }
    /// The plugin provider of a profile's driver (`claude_cli`, `codex_cli`); None where unknown.
    pub fn of_driver(driver: &str) -> Option<Self> {
        match driver {
            "claude_cli" => Some(Self::ClaudeCode),
            "codex_cli" => Some(Self::Codex),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PluginSubject {
    Agent,
    Department,
}
impl PluginSubject {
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
pub struct PluginView {
    pub id: Uuid,
    pub name: String,
    pub provider: PluginProvider,
    pub source: String,
    pub note: String,
    pub enabled: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct PluginLink {
    pub plugin_id: Uuid,
    pub subject: PluginSubject,
    pub subject_id: Uuid,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct PluginOverview {
    pub plugins: Vec<PluginView>,
    pub links: Vec<PluginLink>,
}

/// What a runner may know about a plugin an agent should have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct EffectivePlugin {
    pub name: String,
    pub provider: PluginProvider,
    pub source: String,
}

pub fn validate_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.len() > 100 || name.chars().any(char::is_control) {
        return Err(Error::InvalidInput);
    }
    Ok(name.to_owned())
}

pub fn validate_note(note: &str) -> Result<String> {
    let note = note.trim();
    if note.len() > MAX_NOTE_BYTES || note.chars().any(char::is_control) {
        return Err(Error::InvalidInput);
    }
    Ok(note.to_owned())
}

fn word(value: &str) -> bool {
    !value.is_empty()
        && value.as_bytes()[0].is_ascii_alphanumeric()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        && !value.contains("..")
}

/// A plain marketplace or plugin id (`name`, `owner/name`, `name@marketplace`), an `https://` or
/// `ssh://` git address, or an scp-style `git@host:owner/repo.git`. Only a narrow character set
/// passes, so the value can never carry whitespace, quotes or shell metacharacters, and it never
/// starts with `-`. Pure: nothing is resolved or fetched.
pub fn validate_source(raw: &str) -> Result<String> {
    let raw = raw.trim();
    if raw.is_empty()
        || raw.len() > MAX_SOURCE_BYTES
        || !raw.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(b, b'.' | b'_' | b'-' | b'/' | b':' | b'@' | b'+' | b'%')
        })
    {
        return Err(Error::InvalidInput);
    }
    let ok = if raw.starts_with("https://") || raw.starts_with("ssh://") {
        // The parser would fold `..` away, so the spelling is judged first.
        !raw.contains("..")
            && url::Url::parse(raw).is_ok_and(|url| {
                url.host_str().is_some()
                    && url.password().is_none()
                    && (url.scheme() == "ssh" || url.username().is_empty())
                    && url.query().is_none()
                    && url.fragment().is_none()
                    && url.port() != Some(0)
                    && url.path().len() > 1
            })
    } else if let Some((user_host, path)) = raw.split_once(':') {
        match user_host.split_once('@') {
            Some((user, host)) => {
                word(user)
                    && word(host)
                    && !path.is_empty()
                    && !path.starts_with('/')
                    && !path.contains("//")
                    && !path.contains("..")
                    && !path.contains(':')
                    && !path.contains('@')
            }
            None => false,
        }
    } else {
        let (path, marketplace) = match raw.split_once('@') {
            Some((path, marketplace)) => (path, Some(marketplace)),
            None => (raw, None),
        };
        let parts: Vec<&str> = path.split('/').collect();
        parts.len() <= 2 && parts.iter().all(|p| word(p)) && marketplace.is_none_or(word)
    };
    if ok {
        Ok(raw.to_owned())
    } else {
        Err(Error::InvalidInput)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sources_are_plain_references() {
        for ok in [
            "context7",
            "owner/plugin",
            "plugin@marketplace",
            "owner/plugin@market.place",
            "https://github.com/owner/repo.git",
            "ssh://git@github.com/owner/repo.git",
            "git@github.com:owner/repo.git",
        ] {
            assert!(validate_source(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "-rf",
            "a b",
            "a;b",
            "$(id)",
            "a`b`",
            "a|b",
            "a&b",
            "x\ny",
            "http://github.com/owner/repo",
            "file:///etc/passwd",
            "https://user:pw@github.com/owner/repo",
            "https://token@github.com/owner/repo",
            "https://github.com/owner/repo?x=1",
            "https://github.com/owner/repo#x",
            "https://github.com/../x",
            "https://",
            "a/b/c",
            "../x",
            "git@github.com:/owner/repo",
            "host:owner/repo",
            &"a".repeat(513),
        ] {
            assert!(validate_source(bad).is_err(), "{bad}");
        }
    }
}
