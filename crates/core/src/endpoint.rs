//! Explicit endpoint configuration is authority; model messages never choose destinations.
use crate::{Error, Result, Secret, Uuid};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EndpointSource {
    Local,
    ApiKey,
}
impl EndpointSource {
    pub fn key(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::ApiKey => "api_key",
        }
    }
}
impl std::str::FromStr for EndpointSource {
    type Err = Error;
    fn from_str(value: &str) -> Result<Self> {
        match value {
            "local" => Ok(Self::Local),
            "api_key" => Ok(Self::ApiKey),
            _ => Err(Error::InvalidInput),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EndpointView {
    pub profile_id: Uuid,
    pub origin: String,
    pub model: String,
    pub source: EndpointSource,
    pub enabled: bool,
    pub api_key_configured: bool,
    pub api_key_opt_in: bool,
    pub revision: u64,
}

/// Curated local OpenAI-compatible model presets for operator-run inference servers
/// (such as llama.cpp, Ollama, or vLLM bound to loopback).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct LocalModelPreset {
    pub id: &'static str,
    pub display_name: &'static str,
    pub model: &'static str,
    pub ollama_tag: &'static str,
    pub quantization: &'static str,
    pub vram_gb_estimate: u8,
    pub default_origin: &'static str,
    pub context_window: u32,
}

pub const LOCAL_MODEL_PRESETS: &[LocalModelPreset] = &[
    LocalModelPreset {
        id: "qwen3-coder-30b-a3b-q5_k_m",
        display_name: "Qwen3-Coder-30B-A3B-Instruct (Q5_K_M)",
        model: "Qwen3-Coder-30B-A3B-Instruct-Q5_K_M",
        ollama_tag: "qwen3-coder:30b",
        quantization: "Q5_K_M",
        vram_gb_estimate: 19,
        default_origin: "http://127.0.0.1:11434",
        context_window: 65_536,
    },
    LocalModelPreset {
        id: "qwen3.6-35b-a3b",
        display_name: "Qwen3.6-35B-A3B",
        model: "Qwen3.6-35B-A3B",
        ollama_tag: "hf.co/unsloth/Qwen3.6-35B-A3B-GGUF:UD-Q4_K_XL",
        quantization: "UD-Q4_K_XL",
        vram_gb_estimate: 20,
        default_origin: "http://127.0.0.1:11434",
        context_window: 65_536,
    },
];

pub fn find_local_model_preset(id: &str) -> Option<&'static LocalModelPreset> {
    LOCAL_MODEL_PRESETS.iter().find(|preset| preset.id == id)
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LocalModelItemStatus {
    pub id: &'static str,
    pub display_name: &'static str,
    pub model: &'static str,
    pub ollama_tag: &'static str,
    pub quantization: &'static str,
    pub vram_gb_estimate: u8,
    pub installed: bool,
    pub running: bool,
    pub pulling: bool,
    pub pull_percent: u8,
    pub pull_status: String,
    pub pull_completed_mb: u64,
    pub pull_total_mb: u64,
    pub pull_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LocalModelsStatus {
    pub enabled: bool,
    pub reachable: bool,
    pub origin: Option<String>,
    pub auto_unload_idle: &'static str,
    pub models: Vec<LocalModelItemStatus>,
}

/// Pure shared validation; returns an origin with URL normalization, never performs I/O.
pub fn validate_endpoint(
    origin: &str,
    model: &str,
    source: EndpointSource,
    api_key: Option<&Secret>,
    api_key_opt_in: bool,
    enabled: bool,
) -> Result<String> {
    if origin.len() > 2048
        || !(origin.starts_with("http://") || origin.starts_with("https://"))
        || origin
            .bytes()
            .any(|byte| byte.is_ascii_control() || byte.is_ascii_whitespace())
        || origin.contains(['@', '\\'])
        || model.len() > 200
        || model.trim().is_empty()
        || model.chars().any(char::is_control)
        || api_key.is_some_and(|key| {
            key.expose().is_empty()
                || key.expose().len() > 4096
                || !key.expose().bytes().all(|byte| byte.is_ascii_graphic())
        })
    {
        return Err(Error::InvalidInput);
    }
    let url = url::Url::parse(origin).map_err(|_| Error::InvalidInput)?;
    if url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port() == Some(0)
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(Error::InvalidInput);
    }
    let (_, authority) = origin.split_once("://").ok_or(Error::InvalidInput)?;
    let authority = authority.strip_suffix('/').unwrap_or(authority);
    if authority.contains('/') {
        return Err(Error::InvalidInput);
    }
    match source {
        EndpointSource::Local => {
            // Inspect the original host before URL normalization: aliases such as 127.1 or
            // integer/hex IPv4 forms must not become silently accepted loopback destinations.
            let host = if let Some(rest) = authority.strip_prefix('[') {
                rest.split_once(']')
                    .map(|(host, _)| host)
                    .ok_or(Error::InvalidInput)?
            } else {
                authority.split(':').next().ok_or(Error::InvalidInput)?
            };
            let address: std::net::IpAddr = host.parse().map_err(|_| Error::InvalidInput)?;
            if !address.is_loopback() || host != address.to_string() {
                return Err(Error::InvalidInput);
            }
        }
        EndpointSource::ApiKey => {
            if url.scheme() != "https" {
                return Err(Error::InvalidInput);
            }
            if enabled && (api_key.is_none() || !api_key_opt_in) {
                return Err(Error::Forbidden);
            }
        }
    }
    Ok(url.origin().ascii_serialization())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_origins_are_literal_canonical_loopback_only() {
        for origin in ["http://127.0.0.1:1234/", "https://[::1]:1234"] {
            assert!(
                validate_endpoint(
                    origin,
                    "local model",
                    EndpointSource::Local,
                    None,
                    false,
                    true
                )
                .is_ok()
            );
        }
        for origin in [
            "http://localhost:1234",
            "http://127.1:1234",
            "http://2130706433:1234",
            "http://0x7f000001:1234",
            "http://127.0.0.1:0",
            "http://127.0.0.1/route",
            "http://127.0.0.1?x=1",
            "http://127.0.0.1#x",
            "http://user@127.0.0.1",
            "http://192.168.1.1",
            "http://[0:0:0:0:0:0:0:1]",
        ] {
            assert!(
                validate_endpoint(origin, "model", EndpointSource::Local, None, false, true)
                    .is_err(),
                "{origin}"
            );
        }
    }
    #[test]
    fn curated_local_model_presets_validate_cleanly() {
        assert!(LOCAL_MODEL_PRESETS.iter().any(|preset| preset.model
            == "Qwen3-Coder-30B-A3B-Instruct-Q5_K_M"
            && preset.quantization == "Q5_K_M"));
        assert!(
            LOCAL_MODEL_PRESETS
                .iter()
                .any(|preset| preset.model == "Qwen3.6-35B-A3B")
        );
        for preset in LOCAL_MODEL_PRESETS {
            assert!(
                validate_endpoint(
                    preset.default_origin,
                    preset.model,
                    EndpointSource::Local,
                    None,
                    false,
                    true,
                )
                .is_ok(),
                "{}",
                preset.id
            );
        }
    }
    #[test]
    fn api_spending_requires_explicit_consent_only_when_enabled() {
        assert!(
            validate_endpoint(
                "https://api.example.test",
                "model",
                EndpointSource::ApiKey,
                None,
                false,
                false
            )
            .is_ok()
        );
        assert!(matches!(
            validate_endpoint(
                "https://api.example.test",
                "model",
                EndpointSource::ApiKey,
                None,
                false,
                true
            ),
            Err(Error::Forbidden)
        ));
        let key = Secret::new("fixture-key".into());
        assert!(
            validate_endpoint(
                "https://api.example.test",
                "model",
                EndpointSource::ApiKey,
                Some(&key),
                true,
                true
            )
            .is_ok()
        );
        assert!(
            validate_endpoint(
                "http://api.example.test",
                "model",
                EndpointSource::ApiKey,
                Some(&key),
                true,
                true
            )
            .is_err()
        );
        assert!(
            validate_endpoint(
                "https://api.example.test",
                "bad\nmodel",
                EndpointSource::ApiKey,
                Some(&key),
                true,
                true
            )
            .is_err()
        );
    }
}
