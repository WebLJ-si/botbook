//! Bounded, non-executable rich collaboration message blocks.
//!
//! Blocks carry typed data only. Images reference Botbook artifacts by identifier;
//! clients resolve them through the existing authenticated artifact API. Custom
//! elements name a client-owned component from a fixed registry and never carry code.
use serde::{Deserialize, Serialize};
use thiserror::Error;
use utoipa::ToSchema;

use crate::Uuid;

pub const MAX_RICH_BLOCKS: usize = 8;
pub const MAX_RICH_BLOCK_BYTES: usize = 8 * 1024;
pub const MAX_COLLABORATION_MESSAGE_CONTENT_BYTES: usize = 32 * 1024;
const MAX_LABEL_BYTES: usize = 128;
const MAX_ALT_TEXT_BYTES: usize = 512;
const MAX_CHART_LABELS: usize = 24;
const MAX_CHART_SERIES: usize = 4;
const MAX_KEY_VALUE_ROWS: usize = 16;
const MAX_COMPONENT_VALUE_BYTES: usize = 512;
const MAX_CHART_VALUE_ABS: i64 = 1_000_000_000_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RichMessageBlock {
    Chart {
        title: String,
        alt_text: String,
        labels: Vec<String>,
        series: Vec<RichChartSeries>,
    },
    Image {
        artifact_id: Uuid,
        alt_text: String,
    },
    CustomElement {
        alt_text: String,
        element: RichCustomElement,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RichChartSeries {
    pub label: String,
    pub values: Vec<i64>,
}

/// These component variants are the complete server-approved client component registry.
/// Clients may render them in their sandboxed component host; the server never executes them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "component", rename_all = "snake_case", deny_unknown_fields)]
pub enum RichCustomElement {
    StatusBadge {
        label: String,
        status: RichStatus,
    },
    MetricCard {
        label: String,
        value: String,
        unit: Option<String>,
    },
    KeyValueList {
        title: String,
        rows: Vec<RichKeyValue>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RichStatus {
    Neutral,
    Info,
    Success,
    Warning,
    Danger,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RichKeyValue {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RichMessageChannel {
    Web,
    Telegram,
    Discord,
    Slack,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderedRichMessage {
    Structured {
        content: String,
        blocks: Vec<RichMessageBlock>,
    },
    TextFallback(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RichBlockError {
    #[error("rich message has too many blocks")]
    TooManyBlocks,
    #[error("rich message block payload is too large")]
    PayloadTooLarge,
    #[error("rich message block is invalid")]
    InvalidBlock,
}

impl RichMessageBlock {
    fn validate(&self) -> Result<(), RichBlockError> {
        match self {
            Self::Chart {
                title,
                alt_text,
                labels,
                series,
            } => {
                bounded(title, MAX_LABEL_BYTES)?;
                bounded(alt_text, MAX_ALT_TEXT_BYTES)?;
                if labels.is_empty()
                    || labels.len() > MAX_CHART_LABELS
                    || series.is_empty()
                    || series.len() > MAX_CHART_SERIES
                    || series.iter().any(|item| {
                        bounded(&item.label, MAX_LABEL_BYTES).is_err()
                            || item.values.len() != labels.len()
                            || item
                                .values
                                .iter()
                                .any(|value| value.unsigned_abs() > MAX_CHART_VALUE_ABS as u64)
                    })
                    || labels
                        .iter()
                        .any(|label| bounded(label, MAX_LABEL_BYTES).is_err())
                {
                    return Err(RichBlockError::InvalidBlock);
                }
            }
            Self::Image { alt_text, .. } => bounded(alt_text, MAX_ALT_TEXT_BYTES)?,
            Self::CustomElement { alt_text, element } => {
                bounded(alt_text, MAX_ALT_TEXT_BYTES)?;
                match element {
                    RichCustomElement::StatusBadge { label, .. } => {
                        bounded(label, MAX_LABEL_BYTES)?;
                    }
                    RichCustomElement::MetricCard { label, value, unit } => {
                        bounded(label, MAX_LABEL_BYTES)?;
                        bounded(value, MAX_COMPONENT_VALUE_BYTES)?;
                        if let Some(unit) = unit {
                            bounded(unit, MAX_LABEL_BYTES)?;
                        }
                    }
                    RichCustomElement::KeyValueList { title, rows } => {
                        bounded(title, MAX_LABEL_BYTES)?;
                        if rows.is_empty() || rows.len() > MAX_KEY_VALUE_ROWS {
                            return Err(RichBlockError::InvalidBlock);
                        }
                        for row in rows {
                            bounded(&row.key, MAX_LABEL_BYTES)?;
                            bounded(&row.value, MAX_COMPONENT_VALUE_BYTES)?;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn fallback_text(&self) -> &str {
        match self {
            Self::Chart { alt_text, .. }
            | Self::Image { alt_text, .. }
            | Self::CustomElement { alt_text, .. } => alt_text,
        }
    }
}

pub fn validate_rich_blocks(blocks: &[RichMessageBlock]) -> Result<(), RichBlockError> {
    if blocks.len() > MAX_RICH_BLOCKS {
        return Err(RichBlockError::TooManyBlocks);
    }
    for block in blocks {
        block.validate()?;
    }
    let encoded = serde_json::to_vec(blocks).map_err(|_| RichBlockError::InvalidBlock)?;
    if encoded.len() > MAX_RICH_BLOCK_BYTES {
        return Err(RichBlockError::PayloadTooLarge);
    }
    Ok(())
}

/// Web clients receive typed blocks; current text-only channel adapters use alt text.
/// This pure formatter is the shared fallback contract and does not dispatch messages.
pub fn render_rich_message(
    channel: RichMessageChannel,
    content: &str,
    blocks: &[RichMessageBlock],
) -> Result<RenderedRichMessage, RichBlockError> {
    if content.trim().is_empty()
        || content.len() > MAX_COLLABORATION_MESSAGE_CONTENT_BYTES
        || content
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err(RichBlockError::InvalidBlock);
    }
    validate_rich_blocks(blocks)?;
    if channel == RichMessageChannel::Web {
        return Ok(RenderedRichMessage::Structured {
            content: content.to_owned(),
            blocks: blocks.to_vec(),
        });
    }
    let mut fallback = content.to_owned();
    for block in blocks {
        if !fallback.is_empty() {
            fallback.push('\n');
        }
        fallback.push_str(block.fallback_text());
    }
    Ok(RenderedRichMessage::TextFallback(fallback))
}

fn bounded(value: &str, max_bytes: usize) -> Result<(), RichBlockError> {
    if value.trim().is_empty() || value.len() > max_bytes || value.chars().any(char::is_control) {
        return Err(RichBlockError::InvalidBlock);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(alt_text: &str) -> RichMessageBlock {
        RichMessageBlock::Image {
            artifact_id: Uuid::nil(),
            alt_text: alt_text.to_owned(),
        }
    }

    #[test]
    fn rich_blocks_accept_bounded_typed_chart_image_and_registered_components() {
        let blocks = vec![
            RichMessageBlock::Chart {
                title: "Requests".into(),
                alt_text: "Requests rose from 3 to 5".into(),
                labels: vec!["Mon".into(), "Tue".into()],
                series: vec![RichChartSeries {
                    label: "count".into(),
                    values: vec![3, 5],
                }],
            },
            image("Deployment diagram"),
            RichMessageBlock::CustomElement {
                alt_text: "Status: healthy".into(),
                element: RichCustomElement::StatusBadge {
                    label: "Status".into(),
                    status: RichStatus::Success,
                },
            },
        ];
        assert_eq!(validate_rich_blocks(&blocks), Ok(()));
        let encoded = serde_json::to_string(&blocks).unwrap();
        let decoded: Vec<RichMessageBlock> = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, blocks);
    }

    #[test]
    fn rich_blocks_reject_unknown_fields_and_code_or_url_fields() {
        let unknown = r#"{"kind":"image","artifact_id":"00000000-0000-0000-0000-000000000000","alt_text":"diagram","url":"https://example.invalid/x"}"#;
        assert!(serde_json::from_str::<RichMessageBlock>(unknown).is_err());
        let code = r#"{"kind":"custom_element","alt_text":"x","element":{"component":"status_badge","label":"x","status":"success","html":"<script>alert(1)</script>"}}"#;
        assert!(serde_json::from_str::<RichMessageBlock>(code).is_err());
    }

    #[test]
    fn rich_blocks_enforce_block_count_shape_and_payload_bounds() {
        assert_eq!(
            validate_rich_blocks(&vec![image("x"); MAX_RICH_BLOCKS + 1]),
            Err(RichBlockError::TooManyBlocks)
        );
        let mismatch = RichMessageBlock::Chart {
            title: "Chart".into(),
            alt_text: "Chart".into(),
            labels: vec!["A".into(), "B".into()],
            series: vec![RichChartSeries {
                label: "count".into(),
                values: vec![1],
            }],
        };
        assert_eq!(
            validate_rich_blocks(&[mismatch]),
            Err(RichBlockError::InvalidBlock)
        );
        assert_eq!(
            validate_rich_blocks(&[image(&"x".repeat(MAX_ALT_TEXT_BYTES + 1))]),
            Err(RichBlockError::InvalidBlock)
        );
        let oversized = vec![
            RichMessageBlock::CustomElement {
                alt_text: "a".repeat(MAX_ALT_TEXT_BYTES),
                element: RichCustomElement::MetricCard {
                    label: "l".repeat(MAX_LABEL_BYTES),
                    value: "v".repeat(MAX_COMPONENT_VALUE_BYTES),
                    unit: Some("u".repeat(MAX_LABEL_BYTES)),
                },
            };
            MAX_RICH_BLOCKS
        ];
        assert_eq!(
            validate_rich_blocks(&oversized),
            Err(RichBlockError::PayloadTooLarge)
        );
    }

    #[test]
    fn text_channels_receive_fallback_and_web_receives_structured_blocks() {
        let blocks = vec![image("Architecture image")];
        assert_eq!(
            render_rich_message(RichMessageChannel::Telegram, "Overview", &blocks),
            Ok(RenderedRichMessage::TextFallback(
                "Overview\nArchitecture image".into()
            ))
        );
        assert_eq!(
            render_rich_message(RichMessageChannel::Discord, "Overview", &blocks),
            Ok(RenderedRichMessage::TextFallback(
                "Overview\nArchitecture image".into()
            ))
        );
        assert_eq!(
            render_rich_message(RichMessageChannel::Slack, "Overview", &blocks),
            Ok(RenderedRichMessage::TextFallback(
                "Overview\nArchitecture image".into()
            ))
        );
        assert_eq!(
            render_rich_message(RichMessageChannel::Web, "Overview", &blocks),
            Ok(RenderedRichMessage::Structured {
                content: "Overview".into(),
                blocks: blocks.clone(),
            })
        );
        assert_eq!(
            render_rich_message(
                RichMessageChannel::Telegram,
                &"x".repeat(MAX_COLLABORATION_MESSAGE_CONTENT_BYTES + 1),
                &blocks
            ),
            Err(RichBlockError::InvalidBlock)
        );
    }
}
