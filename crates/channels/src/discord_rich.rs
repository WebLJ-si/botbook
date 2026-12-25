//! Pure, bounded serializer for the server rich-message contract to Discord JSON.
//!
//! This module has no HTTP client, credentials, network access, artifact lookup,
//! or channel activation. User strings remain data and outbound mentions are
//! explicitly disabled in every payload.
use botbook_core::{
    Error, RenderedRichMessage, RichCustomElement, RichMessageBlock, RichMessageChannel,
    RichStatus, render_rich_message,
};
use serde::Serialize;

const DISCORD_MESSAGE_CONTENT_MAX_CHARS: usize = 2_000;
const DISCORD_EMBED_TITLE_MAX_CHARS: usize = 256;
const DISCORD_EMBED_DESCRIPTION_MAX_CHARS: usize = 4_096;
const DISCORD_EMBED_FIELD_NAME_MAX_CHARS: usize = 256;
const DISCORD_EMBED_FIELD_VALUE_MAX_CHARS: usize = 1_024;
const DISCORD_EMBED_MAX_FIELDS: usize = 25;
const DISCORD_EMBED_MAX_PER_MESSAGE: usize = 10;
const DISCORD_EMBED_TEXT_MAX_CHARS_PER_MESSAGE: usize = 6_000;
const MAX_DISCORD_MESSAGES_PER_RENDER: usize = 32;
const MAX_SERIALIZED_RENDER_BYTES: usize = 128 * 1024;

#[derive(Debug, Serialize)]
struct CreateMessage<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<&'a str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    embeds: Vec<Embed>,
    allowed_mentions: AllowedMentions,
}

#[derive(Debug, Serialize)]
struct AllowedMentions {
    parse: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
struct Embed {
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    fields: Vec<EmbedField>,
}

#[derive(Debug, Clone, Serialize)]
struct EmbedField {
    name: String,
    value: String,
    inline: bool,
}

impl Embed {
    fn text_chars(&self) -> usize {
        self.title.as_deref().map_or(0, |s| s.chars().count())
            + self.description.as_deref().map_or(0, |s| s.chars().count())
            + self
                .fields
                .iter()
                .map(|field| field.name.chars().count() + field.value.chars().count())
                .sum::<usize>()
    }

    fn is_discord_valid(&self) -> bool {
        self.title
            .as_deref()
            .is_none_or(|value| value.chars().count() <= DISCORD_EMBED_TITLE_MAX_CHARS)
            && self
                .description
                .as_deref()
                .is_none_or(|value| value.chars().count() <= DISCORD_EMBED_DESCRIPTION_MAX_CHARS)
            && self.fields.len() <= DISCORD_EMBED_MAX_FIELDS
            && self.fields.iter().all(|field| {
                field.name.chars().count() <= DISCORD_EMBED_FIELD_NAME_MAX_CHARS
                    && field.value.chars().count() <= DISCORD_EMBED_FIELD_VALUE_MAX_CHARS
            })
            && self.text_chars() <= DISCORD_EMBED_TEXT_MAX_CHARS_PER_MESSAGE
    }
}

/// Convert one bounded Botbook message into one or more Discord Create Message
/// JSON bodies. Unsupported or Discord-over-budget blocks remain represented by
/// their required plain-text fallback; blocks that fit become simple embeds.
pub fn render_discord_message_payloads(
    content: &str,
    blocks: &[RichMessageBlock],
) -> Result<Vec<Vec<u8>>, Error> {
    let RenderedRichMessage::TextFallback(fallback) =
        render_rich_message(RichMessageChannel::Discord, content, blocks)
            .map_err(|_| Error::InvalidInput)?
    else {
        return Err(Error::InvalidInput);
    };

    let embeds = blocks
        .iter()
        .filter_map(discord_embed)
        .filter(Embed::is_discord_valid)
        .collect::<Vec<_>>();
    let text_chunks = chunk_text(&fallback, DISCORD_MESSAGE_CONTENT_MAX_CHARS);
    let embed_groups = group_embeds(embeds);
    let message_count = text_chunks.len().max(embed_groups.len());
    if message_count == 0 || message_count > MAX_DISCORD_MESSAGES_PER_RENDER {
        return Err(Error::InvalidInput);
    }

    let mut payloads = Vec::with_capacity(message_count);
    let mut total_bytes = 0_usize;
    for index in 0..message_count {
        let message = CreateMessage {
            content: text_chunks.get(index).map(String::as_str),
            embeds: embed_groups.get(index).cloned().unwrap_or_default(),
            allowed_mentions: AllowedMentions { parse: Vec::new() },
        };
        let bytes = serde_json::to_vec(&message).map_err(|_| Error::InvalidInput)?;
        total_bytes = total_bytes
            .checked_add(bytes.len())
            .filter(|size| *size <= MAX_SERIALIZED_RENDER_BYTES)
            .ok_or(Error::InvalidInput)?;
        payloads.push(bytes);
    }
    Ok(payloads)
}

fn discord_embed(block: &RichMessageBlock) -> Option<Embed> {
    let embed = match block {
        RichMessageBlock::Chart {
            title,
            labels,
            series,
            ..
        } => {
            let fields = series
                .iter()
                .map(|item| {
                    let value = labels
                        .iter()
                        .zip(&item.values)
                        .map(|(label, value)| format!("{label}: {value}"))
                        .collect::<Vec<_>>()
                        .join("\n");
                    EmbedField {
                        name: item.label.clone(),
                        value,
                        inline: false,
                    }
                })
                .collect();
            Embed {
                title: Some(title.clone()),
                description: None,
                fields,
            }
        }
        RichMessageBlock::Image { .. } => return None,
        RichMessageBlock::CustomElement { element, .. } => match element {
            RichCustomElement::StatusBadge { label, status } => Embed {
                title: Some(label.clone()),
                description: None,
                fields: vec![EmbedField {
                    name: "Status".into(),
                    value: status_label(*status).into(),
                    inline: true,
                }],
            },
            RichCustomElement::MetricCard { label, value, unit } => Embed {
                title: Some(label.clone()),
                description: None,
                fields: vec![EmbedField {
                    name: "Value".into(),
                    value: match unit {
                        Some(unit) => format!("{value} {unit}"),
                        None => value.clone(),
                    },
                    inline: true,
                }],
            },
            RichCustomElement::KeyValueList { title, rows } => Embed {
                title: Some(title.clone()),
                description: None,
                fields: rows
                    .iter()
                    .map(|row| EmbedField {
                        name: row.key.clone(),
                        value: row.value.clone(),
                        inline: false,
                    })
                    .collect(),
            },
        },
    };
    Some(embed)
}

fn status_label(status: RichStatus) -> &'static str {
    match status {
        RichStatus::Neutral => "Neutral",
        RichStatus::Info => "Info",
        RichStatus::Success => "Success",
        RichStatus::Warning => "Warning",
        RichStatus::Danger => "Danger",
    }
}

fn group_embeds(embeds: Vec<Embed>) -> Vec<Vec<Embed>> {
    let mut groups = Vec::<Vec<Embed>>::new();
    let mut group_chars = 0_usize;
    for embed in embeds {
        let chars = embed.text_chars();
        let group = groups.last_mut();
        if group.is_none_or(|items| {
            items.len() >= DISCORD_EMBED_MAX_PER_MESSAGE
                || group_chars + chars > DISCORD_EMBED_TEXT_MAX_CHARS_PER_MESSAGE
        }) {
            groups.push(Vec::new());
            group_chars = 0;
        }
        if let Some(group) = groups.last_mut() {
            group.push(embed);
            group_chars += chars;
        }
    }
    groups
}

fn chunk_text(value: &str, max_chars: usize) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut chars = 0;
    for character in value.chars() {
        if chars == max_chars {
            chunks.push(std::mem::take(&mut current));
            chars = 0;
        }
        current.push(character);
        chars += 1;
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    // Discord rejects whitespace-only messages; such chunks are dropped.
    chunks.retain(|chunk| !chunk.trim().is_empty());
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{RichChartSeries, RichKeyValue, Uuid};
    use serde_json::Value;

    fn json_payloads(content: &str, blocks: &[RichMessageBlock]) -> Vec<Value> {
        render_discord_message_payloads(content, blocks)
            .expect("bounded fixture should render")
            .iter()
            .map(|bytes| serde_json::from_slice(bytes).expect("renderer emits JSON"))
            .collect()
    }

    #[test]
    fn discord_rich_renderer_maps_chart_and_component_blocks_to_bounded_embeds() {
        let blocks = vec![
            RichMessageBlock::Chart {
                title: "Deploys".into(),
                alt_text: "Deploy counts by day".into(),
                labels: vec!["Mon".into(), "Tue".into()],
                series: vec![RichChartSeries {
                    label: "count".into(),
                    values: vec![2, 4],
                }],
            },
            RichMessageBlock::CustomElement {
                alt_text: "Service is healthy".into(),
                element: RichCustomElement::StatusBadge {
                    label: "API".into(),
                    status: RichStatus::Success,
                },
            },
            RichMessageBlock::CustomElement {
                alt_text: "Queue depth 7 jobs".into(),
                element: RichCustomElement::MetricCard {
                    label: "Queue depth".into(),
                    value: "7".into(),
                    unit: Some("jobs".into()),
                },
            },
            RichMessageBlock::CustomElement {
                alt_text: "Deployment summary".into(),
                element: RichCustomElement::KeyValueList {
                    title: "Summary".into(),
                    rows: vec![RichKeyValue {
                        key: "region".into(),
                        value: "eu".into(),
                    }],
                },
            },
        ];
        let payloads = json_payloads("Build report", &blocks);
        assert_eq!(payloads.len(), 1);
        assert_eq!(payloads[0]["embeds"].as_array().map(Vec::len), Some(4));
        assert!(payloads[0]["content"].as_str().is_some_and(|text| {
            text.contains("Deploy counts by day") && text.contains("Queue depth 7 jobs")
        }));
        assert_eq!(
            payloads[0]["allowed_mentions"]["parse"],
            serde_json::json!([])
        );
    }

    #[test]
    fn discord_rich_renderer_keeps_image_alt_text_and_disables_mentions() {
        let blocks = vec![RichMessageBlock::Image {
            artifact_id: Uuid::nil(),
            alt_text: "Architecture image unavailable as attachment".into(),
        }];
        let payloads = json_payloads("Diagram @everyone", &blocks);
        assert!(
            payloads[0]["content"]
                .as_str()
                .is_some_and(|text| text.contains("Architecture image unavailable as attachment"))
        );
        assert!(payloads[0].get("embeds").is_none());
        assert_eq!(
            payloads[0]["allowed_mentions"]["parse"],
            serde_json::json!([])
        );
    }

    #[test]
    fn discord_rich_renderer_groups_embeds_at_aggregate_character_budget() {
        let labels = (0..10).map(|_| "L".repeat(96)).collect::<Vec<_>>();
        let chart = |title: &str| RichMessageBlock::Chart {
            title: title.into(),
            alt_text: format!("{title} fallback"),
            labels: labels.clone(),
            series: (0..3)
                .map(|index| RichChartSeries {
                    label: format!("series-{index}"),
                    values: vec![1; labels.len()],
                })
                .collect(),
        };
        let payloads = json_payloads("Chart report", &[chart("First"), chart("Second")]);
        assert_eq!(payloads.len(), 2);
        assert_eq!(payloads[0]["embeds"].as_array().map(Vec::len), Some(1));
        assert_eq!(payloads[1]["embeds"].as_array().map(Vec::len), Some(1));
        assert!(payloads[1].get("content").is_none());
    }

    #[test]
    fn discord_rich_renderer_splits_long_fallback_by_unicode_character_limit() {
        let content = "🧭".repeat(2_001);
        let payloads = json_payloads(&content, &[]);
        assert_eq!(payloads.len(), 2);
        let chunks = payloads
            .iter()
            .map(|payload| payload["content"].as_str().expect("content chunk"))
            .collect::<Vec<_>>();
        assert!(chunks.iter().all(|chunk| chunk.chars().count() <= 2_000));
        assert_eq!(chunks.concat(), content);
    }

    #[test]
    fn discord_rich_renderer_drops_whitespace_only_chunks() {
        assert_eq!(chunk_text("     x", 3), vec!["  x"]);
    }

    #[test]
    fn discord_rich_renderer_falls_back_when_embed_exceeds_discord_budget() {
        let blocks = vec![RichMessageBlock::CustomElement {
            alt_text: "Detailed list is available in text".into(),
            element: RichCustomElement::KeyValueList {
                title: "Large list".into(),
                rows: (0..16)
                    .map(|index| RichKeyValue {
                        key: format!("key-{index}-{}", "k".repeat(120)),
                        value: "v".repeat(260),
                    })
                    .collect(),
            },
        }];
        let payloads = json_payloads("Details", &blocks);
        assert!(payloads[0].get("embeds").is_none());
        assert!(
            payloads[0]["content"]
                .as_str()
                .is_some_and(|text| text.contains("Detailed list is available in text"))
        );
    }

    #[test]
    fn discord_rich_renderer_rejects_invalid_and_unbounded_domain_values() {
        let invalid = vec![RichMessageBlock::CustomElement {
            alt_text: "\u{7}".into(),
            element: RichCustomElement::StatusBadge {
                label: "API".into(),
                status: RichStatus::Info,
            },
        }];
        assert!(render_discord_message_payloads("Status", &invalid).is_err());

        let oversized_content = "x".repeat(32 * 1024 + 1);
        assert!(render_discord_message_payloads(&oversized_content, &[]).is_err());
    }
}
