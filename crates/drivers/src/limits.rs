//! Subscription limits as reported by the provider's own CLI. Percentages are never estimated.
//!
//! Claude Code prints them for `claude -p /usage` (full `claude auth login` only; a `setup-token`
//! lacks the scope). Codex answers `account/rateLimits/read` on `codex app-server`.

use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitsState {
    Ok,
    /// No usable sign-in; the profile owner has to sign in again.
    LoginRequired,
    /// Signed in with a method that does not report limits (Claude `setup-token`).
    LoginWithoutLimits,
    /// The CLI ran but reported nothing usable.
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LimitWindow {
    /// `five_hour`, `seven_day`, `seven_day_model` or `window`.
    pub key: &'static str,
    /// Model name for a per-model window.
    pub scope: Option<String>,
    pub used_percent: u8,
    /// Unix seconds, when the CLI reports them.
    pub resets_at: Option<i64>,
    /// The CLI's own wording, when it only prints text.
    pub resets_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LimitsReport {
    pub state: LimitsState,
    pub windows: Vec<LimitWindow>,
}

impl LimitsReport {
    pub fn empty(state: LimitsState) -> Self {
        Self {
            state,
            windows: Vec::new(),
        }
    }
    /// The fullest window of a successful reading; the account is only as free as that one.
    pub fn used_percent(&self) -> Option<u8> {
        if self.state != LimitsState::Ok {
            return None;
        }
        self.windows.iter().map(|window| window.used_percent).max()
    }
    fn from_windows(windows: Vec<LimitWindow>) -> Self {
        if windows.is_empty() {
            Self::empty(LimitsState::Unavailable)
        } else {
            Self {
                state: LimitsState::Ok,
                windows,
            }
        }
    }
}

/// True for the CLI messages which mean "sign in again".
pub fn is_auth_failure(message: &str) -> bool {
    let message = message.to_ascii_lowercase();
    [
        "oauth session expired",
        "oauth token has expired",
        "oauth token revoked",
        "failed to authenticate",
        "authentication_error",
        "authentication_failed",
        "please run /login",
        "not logged in",
        "authentication required",
        "401 unauthorized",
        "invalid api key",
    ]
    .iter()
    .any(|needle| message.contains(needle))
}

/// Parses lines such as `Current week (all models): 40% used · resets Dec 3, 5pm`.
pub fn parse_claude_usage(output: &str) -> LimitsReport {
    let windows = output
        .lines()
        .filter_map(|line| {
            let (title, rest) = line.trim().strip_prefix("Current ")?.split_once(": ")?;
            let (percent, rest) = rest.split_once("% used")?;
            let used_percent = percent.trim().parse::<u8>().ok()?.min(100);
            let (key, scope) = match title {
                "session" => ("five_hour", None),
                "week (all models)" => ("seven_day", None),
                other => (
                    "seven_day_model",
                    Some(
                        other
                            .strip_prefix("week (")?
                            .trim_end_matches(')')
                            .chars()
                            .take(40)
                            .collect(),
                    ),
                ),
            };
            let resets_text = rest
                .split_once("resets ")
                .map(|(_, text)| text.trim().chars().take(60).collect());
            Some(LimitWindow {
                key,
                scope,
                used_percent,
                resets_at: None,
                resets_text,
            })
        })
        .collect::<Vec<_>>();
    if windows.is_empty() && is_auth_failure(output) {
        return LimitsReport::empty(LimitsState::LoginRequired);
    }
    LimitsReport::from_windows(windows)
}

/// Parses the JSON lines of a `codex app-server` session; request 2 is the limits read.
pub fn parse_codex_rate_limits(output: &str) -> LimitsReport {
    let Some(reply) = output
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|value| value["id"] == 2)
    else {
        return LimitsReport::empty(LimitsState::Unavailable);
    };
    if let Some(message) = reply["error"]["message"].as_str() {
        return LimitsReport::empty(if is_auth_failure(message) {
            LimitsState::LoginRequired
        } else {
            LimitsState::Unavailable
        });
    }
    let snapshot = &reply["result"]["rateLimits"];
    let windows = ["primary", "secondary"]
        .iter()
        .filter_map(|name| {
            let window = &snapshot[*name];
            let used_percent = window["usedPercent"].as_i64()?.clamp(0, 100) as u8;
            let key = match window["windowDurationMins"].as_i64() {
                Some(300) => "five_hour",
                Some(10_080) => "seven_day",
                _ => "window",
            };
            Some(LimitWindow {
                key,
                scope: None,
                used_percent,
                resets_at: window["resetsAt"].as_i64(),
                resets_text: None,
            })
        })
        .collect();
    LimitsReport::from_windows(windows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_usage_text_becomes_percent_windows() {
        let report = parse_claude_usage(
            "You are currently using your subscription to power your Claude Code usage\n\
             Current session: 12% used · resets 5pm (Europe/Ljubljana)\n\
             Current week (all models): 40% used · resets Dec 3, 5pm\n\
             Current week (Sonnet only): 0% used\n\
             Last 24h · 3 requests: 90% of your usage came from subagents",
        );
        assert_eq!(report.state, LimitsState::Ok);
        let seen = report
            .windows
            .iter()
            .map(|w| (w.key, w.scope.as_deref(), w.used_percent))
            .collect::<Vec<_>>();
        assert_eq!(
            seen,
            [
                ("five_hour", None, 12),
                ("seven_day", None, 40),
                ("seven_day_model", Some("Sonnet only"), 0)
            ]
        );
        assert_eq!(
            report.windows[0].resets_text.as_deref(),
            Some("5pm (Europe/Ljubljana)")
        );
    }

    #[test]
    fn claude_without_percentages_is_never_reported_as_zero() {
        // What a setup-token session prints instead of subscription limits.
        let cost = parse_claude_usage("Total cost:            $0.0000\nTotal duration (API):  0s");
        assert_eq!(cost, LimitsReport::empty(LimitsState::Unavailable));
        let expired = parse_claude_usage("Not logged in · Please run /login");
        assert_eq!(expired.state, LimitsState::LoginRequired);
    }

    #[test]
    fn codex_windows_and_login_errors_are_recognised() {
        let report = parse_codex_rate_limits(concat!(
            r#"{"id":1,"result":{}}"#,
            "\n",
            r#"{"id":2,"result":{"rateLimits":{"primary":{"usedPercent":25,"windowDurationMins":300,"resetsAt":1800000000},"secondary":{"usedPercent":140,"windowDurationMins":10080}}}}"#,
        ));
        assert_eq!(report.state, LimitsState::Ok);
        assert_eq!(report.windows[0].key, "five_hour");
        assert_eq!(report.windows[0].resets_at, Some(1_800_000_000));
        assert_eq!(
            (report.windows[1].key, report.windows[1].used_percent),
            ("seven_day", 100)
        );
        // Captured from codex-cli 0.146.0 while signed out.
        let signed_out = parse_codex_rate_limits(
            r#"{"error":{"code":-32600,"message":"codex account authentication required to read rate limits"},"id":2}"#,
        );
        assert_eq!(signed_out.state, LimitsState::LoginRequired);
        assert_eq!(
            parse_codex_rate_limits("garbage").state,
            LimitsState::Unavailable
        );
    }
}
