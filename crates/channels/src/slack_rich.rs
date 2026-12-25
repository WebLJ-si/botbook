//! Pure, bounded serializer for Botbook rich messages to Slack Block Kit JSON.
//!
//! This module does not send requests, resolve artifact identifiers, or load
//! credentials. All user-controlled text is represented as `plain_text` so it
//! cannot become Slack markup or a mention. Images remain accessible text until
//! an authorized artifact-to-Slack-file resolver exists.
use botbook_core::{
    Error, RenderedRichMessage, RichCustomElement, RichMessageBlock, RichMessageChannel,
    RichStatus, render_rich_message,
};
use serde::Serialize;

const SLACK_SECTION_TEXT_MAX_CHARS: usize = 3_000;
const SLACK_BLOCKS_MAX: usize = 50;
const SLACK_MESSAGE_TEXT_MAX_CHARS: usize = 40_000;
const MAX_SERIALIZED_RENDER_BYTES: usize = 128 * 1024;

#[derive(Debug, Serialize)]
struct MessagePayload {
    text: String,
    blocks: Vec<SectionBlock>,
    mrkdwn: bool,
    parse: &'static str,
    link_names: bool,
    unfurl_links: bool,
    unfurl_media: bool,
}

#[derive(Debug, Serialize)]
struct SectionBlock {
    #[serde(rename = "type")]
    kind: &'static str,
    text: PlainText,
}

#[derive(Debug, Serialize)]
struct PlainText {
    #[serde(rename = "type")]
    kind: &'static str,
    text: String,
}

impl SectionBlock {
    fn new(text: String) -> Self {
        Self {
            kind: "section",
            text: PlainText {
                kind: "plain_text",
                text,
            },
        }
    }
}

/// Convert a validated Botbook message into bounded fields for a Slack
/// `chat.postMessage` request. The destination channel and authentication are
/// deliberately supplied by a separate authorized caller. Top-level `text`
/// retains each block's alt text for notifications and assistive technology.
pub fn render_slack_message_payload(
    content: &str,
    blocks: &[RichMessageBlock],
) -> Result<Vec<u8>, Error> {
    let RenderedRichMessage::TextFallback(fallback) =
        render_rich_message(RichMessageChannel::Slack, content, blocks)
            .map_err(|_| Error::InvalidInput)?
    else {
        return Err(Error::InvalidInput);
    };
    // Slack parses <!channel>, <@U..> and similar tokens in top-level text even with parse=none; escape them.
    let fallback = fallback
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    if fallback.encode_utf16().count() > SLACK_MESSAGE_TEXT_MAX_CHARS {
        return Err(Error::InvalidInput);
    }

    let mut sections = Vec::new();
    push_sections(content, &mut sections)?;
    for block in blocks {
        let rendered = render_block(block);
        push_sections(&rendered, &mut sections)?;
    }
    if sections.is_empty() || sections.len() > SLACK_BLOCKS_MAX {
        return Err(Error::InvalidInput);
    }

    let payload = MessagePayload {
        text: fallback,
        blocks: sections,
        mrkdwn: false,
        parse: "none",
        link_names: false,
        unfurl_links: false,
        unfurl_media: false,
    };
    let bytes = serde_json::to_vec(&payload).map_err(|_| Error::InvalidInput)?;
    if bytes.len() > MAX_SERIALIZED_RENDER_BYTES {
        return Err(Error::InvalidInput);
    }
    Ok(bytes)
}

fn push_sections(value: &str, output: &mut Vec<SectionBlock>) -> Result<(), Error> {
    let mut current = String::new();
    let mut char_count = 0;
    for character in value.chars() {
        let char_width = character.len_utf16();
        if char_count + char_width > SLACK_SECTION_TEXT_MAX_CHARS {
            // Slack rejects whitespace-only section text, so such a split part is dropped.
            let part = std::mem::take(&mut current);
            if !part.trim().is_empty() {
                output.push(SectionBlock::new(part));
                if output.len() >= SLACK_BLOCKS_MAX {
                    return Err(Error::InvalidInput);
                }
            }
            char_count = 0;
        }
        current.push(character);
        char_count += char_width;
    }
    if !current.trim().is_empty() {
        output.push(SectionBlock::new(current));
    }
    if output.len() > SLACK_BLOCKS_MAX {
        return Err(Error::InvalidInput);
    }
    Ok(())
}

fn render_block(block: &RichMessageBlock) -> String {
    match block {
        RichMessageBlock::Chart {
            title,
            labels,
            series,
            ..
        } => {
            let mut rendered = title.clone();
            for item in series {
                rendered.push('\n');
                rendered.push_str(&item.label);
                for (label, value) in labels.iter().zip(&item.values) {
                    rendered.push('\n');
                    rendered.push_str(label);
                    rendered.push_str(": ");
                    rendered.push_str(&value.to_string());
                }
            }
            rendered
        }
        RichMessageBlock::Image { alt_text, .. } => alt_text.clone(),
        RichMessageBlock::CustomElement { element, .. } => match element {
            RichCustomElement::StatusBadge { label, status } => {
                format!("{label}: {}", status_label(*status))
            }
            RichCustomElement::MetricCard { label, value, unit } => match unit {
                Some(unit) => format!("{label}: {value} {unit}"),
                None => format!("{label}: {value}"),
            },
            RichCustomElement::KeyValueList { title, rows } => {
                let mut rendered = title.clone();
                for row in rows {
                    rendered.push('\n');
                    rendered.push_str(&row.key);
                    rendered.push_str(": ");
                    rendered.push_str(&row.value);
                }
                rendered
            }
        },
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{RichChartSeries, RichKeyValue, Uuid};
    use serde_json::Value;

    fn payload(content: &str, blocks: &[RichMessageBlock]) -> Value {
        let bytes = render_slack_message_payload(content, blocks)
            .expect("bounded fixture should serialize");
        serde_json::from_slice(&bytes).expect("renderer emits JSON")
    }

    fn section_text(value: &Value) -> Vec<&str> {
        value["blocks"]
            .as_array()
            .expect("blocks array")
            .iter()
            .map(|block| {
                assert_eq!(block["type"], "section");
                assert_eq!(block["text"]["type"], "plain_text");
                block["text"]["text"].as_str().expect("section text")
            })
            .collect()
    }

    #[test]
    fn slack_rich_renderer_maps_charts_and_components_to_plain_text_sections() {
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
                alt_text: "API is healthy".into(),
                element: RichCustomElement::StatusBadge {
                    label: "API".into(),
                    status: RichStatus::Success,
                },
            },
            RichMessageBlock::CustomElement {
                alt_text: "Queue depth is 7 jobs".into(),
                element: RichCustomElement::MetricCard {
                    label: "Queue depth".into(),
                    value: "7".into(),
                    unit: Some("jobs".into()),
                },
            },
            RichMessageBlock::CustomElement {
                alt_text: "Region is west".into(),
                element: RichCustomElement::KeyValueList {
                    title: "Details".into(),
                    rows: vec![RichKeyValue {
                        key: "Region".into(),
                        value: "west".into(),
                    }],
                },
            },
        ];
        let value = payload("Deployment report", &blocks);
        let sections = section_text(&value);
        assert_eq!(sections[0], "Deployment report");
        assert!(sections[1].contains("Mon: 2"));
        assert!(sections[1].contains("Tue: 4"));
        assert_eq!(sections[2], "API: Success");
        assert_eq!(sections[3], "Queue depth: 7 jobs");
        assert_eq!(sections[4], "Details\nRegion: west");
        for section in sections {
            assert!(section.chars().count() <= SLACK_SECTION_TEXT_MAX_CHARS);
        }
    }

    #[test]
    fn slack_rich_renderer_keeps_image_as_accessible_text_without_url_resolution() {
        let blocks = vec![RichMessageBlock::Image {
            artifact_id: Uuid::nil(),
            alt_text: "Build diagram".into(),
        }];
        let value = payload("Build complete", &blocks);
        assert_eq!(value["text"], "Build complete\nBuild diagram");
        assert_eq!(
            section_text(&value),
            vec!["Build complete", "Build diagram"]
        );
        assert!(value.get("image_url").is_none());
        assert!(value.get("files").is_none());
    }

    #[test]
    fn slack_rich_renderer_uses_plain_text_for_untrusted_markup_and_mentions() {
        let content = "literal <!channel> <@U123> *not markup* https://example.invalid/private";
        let value = payload(content, &[]);
        assert_eq!(
            value["text"],
            "literal &lt;!channel&gt; &lt;@U123&gt; *not markup* https://example.invalid/private"
        );
        assert_eq!(section_text(&value), vec![content]);
        assert_eq!(value["blocks"][0]["text"]["type"], "plain_text");
        assert!(!value["blocks"].to_string().contains("mrkdwn"));
        assert_eq!(value["mrkdwn"], false);
        assert_eq!(value["parse"], "none");
        assert_eq!(value["link_names"], false);
        assert_eq!(value["unfurl_links"], false);
        assert_eq!(value["unfurl_media"], false);
    }

    #[test]
    fn slack_rich_renderer_splits_long_text_on_unicode_boundaries() {
        // Each supplementary-plane emoji uses two UTF-16 units, so 3,001 of
        // them need three sections at the conservative 3,000-unit boundary.
        let content = "🟢".repeat(SLACK_SECTION_TEXT_MAX_CHARS + 1);
        let value = payload(&content, &[]);
        let sections = section_text(&value);
        assert_eq!(sections.len(), 3);
        assert_eq!(
            sections[0].encode_utf16().count(),
            SLACK_SECTION_TEXT_MAX_CHARS
        );
        assert_eq!(
            sections[1].encode_utf16().count(),
            SLACK_SECTION_TEXT_MAX_CHARS
        );
        assert!(
            sections
                .iter()
                .all(|section| section.encode_utf16().count() <= SLACK_SECTION_TEXT_MAX_CHARS)
        );
        assert_eq!(sections.concat(), content);
    }

    #[test]
    fn slack_rich_renderer_drops_whitespace_only_section_parts() {
        let content = format!("{}x", " ".repeat(SLACK_SECTION_TEXT_MAX_CHARS));
        let value = payload(&content, &[]);
        assert_eq!(section_text(&value), vec!["x"]);
    }

    #[test]
    fn slack_rich_renderer_rejects_invalid_or_unbounded_domain_values() {
        let too_many_labels = (0..25).map(|index| format!("label-{index}")).collect();
        let blocks = vec![RichMessageBlock::Chart {
            title: "Chart".into(),
            alt_text: "Chart details".into(),
            labels: too_many_labels,
            series: vec![RichChartSeries {
                label: "series".into(),
                values: vec![0; 25],
            }],
        }];
        assert!(render_slack_message_payload("Report", &blocks).is_err());
        assert!(render_slack_message_payload("\u{0007}bad", &[]).is_err());
    }

    #[test]
    fn slack_rich_renderer_rejects_content_over_the_core_contract_limit() {
        let oversized = "x".repeat(32 * 1024 + 1);
        assert!(render_slack_message_payload(&oversized, &[]).is_err());
    }

    #[test]
    fn slack_rich_renderer_accepts_largest_valid_message_within_slack_bounds() {
        let content = "x".repeat(32 * 1024);
        let repeated_alt = "A".repeat(512);
        let blocks = (0..8)
            .map(|_| RichMessageBlock::Image {
                artifact_id: Uuid::nil(),
                alt_text: repeated_alt.clone(),
            })
            .collect::<Vec<_>>();
        let bytes = render_slack_message_payload(&content, &blocks).expect("maximum valid input");
        assert!(bytes.len() <= MAX_SERIALIZED_RENDER_BYTES);
        let value: Value = serde_json::from_slice(&bytes).expect("renderer emits JSON");
        assert_eq!(
            value["text"].as_str().map(str::len),
            Some(32 * 1024 + 8 * 512 + 8)
        );
        assert!(
            value["blocks"]
                .as_array()
                .is_some_and(|items| items.len() <= 50)
        );
        assert!(
            section_text(&value)
                .iter()
                .all(|section| section.encode_utf16().count() <= SLACK_SECTION_TEXT_MAX_CHARS)
        );
    }

    #[test]
    fn slack_rich_renderer_is_deterministic_and_stays_within_payload_limits() {
        let blocks = vec![RichMessageBlock::CustomElement {
            alt_text: "A <@U123> metric".into(),
            element: RichCustomElement::MetricCard {
                label: "Status".into(),
                value: "ready".into(),
                unit: None,
            },
        }];
        let first = render_slack_message_payload("<@here>", &blocks).expect("valid fixture");
        let second = render_slack_message_payload("<@here>", &blocks).expect("valid fixture");
        assert_eq!(first, second);
        assert!(first.len() <= MAX_SERIALIZED_RENDER_BYTES);
        let value: Value = serde_json::from_slice(&first).expect("renderer emits JSON");
        assert!(
            value["text"]
                .as_str()
                .unwrap_or_default()
                .encode_utf16()
                .count()
                <= SLACK_MESSAGE_TEXT_MAX_CHARS
        );
        assert!(
            value["blocks"]
                .as_array()
                .is_some_and(|items| items.len() <= 50)
        );
    }
}
