//! Pure Telegram payload formatter for validated Botbook rich messages.
//!
//! Telegram receives the shared plain-text alt-text fallback. This module
//! delegates chunking and link-preview suppression to the existing Telegram
//! text formatter. It does not send requests, resolve artifacts, or use tokens.
use botbook_core::{
    Error, RenderedRichMessage, RichMessageBlock, RichMessageChannel, render_rich_message,
};
use serde_json::Value;

// A valid core message has at most 32 KiB of content, eight 512-byte alt
// texts, and eight separators. That is under 36,872 UTF-16 units, so at most
// ten Telegram chunks of 4,096 units each are needed.
const MAX_TELEGRAM_RICH_PAYLOADS: usize = 10;

/// Format a Botbook message as bounded Telegram `sendMessage` payloads.
///
/// Rich blocks become their validated shared alt-text fallback. Artifact IDs
/// are intentionally not resolved or emitted because the channel adapter has
/// no artifact authorization context.
pub fn render_telegram_message_payloads(
    chat: i64,
    content: &str,
    blocks: &[RichMessageBlock],
) -> Result<Vec<Value>, Error> {
    let RenderedRichMessage::TextFallback(fallback) =
        render_rich_message(RichMessageChannel::Telegram, content, blocks)
            .map_err(|_| Error::InvalidInput)?
    else {
        return Err(Error::InvalidInput);
    };
    let payloads = crate::telegram::render(chat, &fallback)?;
    if payloads.is_empty() || payloads.len() > MAX_TELEGRAM_RICH_PAYLOADS {
        return Err(Error::InvalidInput);
    }
    Ok(payloads)
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{
        MAX_COLLABORATION_MESSAGE_CONTENT_BYTES, RichChartSeries, RichCustomElement, RichKeyValue,
        RichStatus, Uuid,
    };

    #[test]
    fn telegram_rich_renderer_uses_shared_accessible_fallback_for_each_block_kind() {
        let blocks = [
            RichMessageBlock::Chart {
                title: "Deploys".into(),
                alt_text: "Deploys by day".into(),
                labels: vec!["Mon".into()],
                series: vec![RichChartSeries {
                    label: "count".into(),
                    values: vec![3],
                }],
            },
            RichMessageBlock::Image {
                artifact_id: Uuid::from_u128(0x1234),
                alt_text: "Release architecture".into(),
            },
            RichMessageBlock::CustomElement {
                alt_text: "Service healthy".into(),
                element: RichCustomElement::StatusBadge {
                    label: "API".into(),
                    status: RichStatus::Success,
                },
            },
        ];

        let payloads = render_telegram_message_payloads(17, "Overview", &blocks)
            .expect("valid shared rich-block contract should render");

        assert_eq!(payloads.len(), 1);
        assert_eq!(payloads[0]["chat_id"], 17);
        assert_eq!(
            payloads[0]["text"],
            "Overview\nDeploys by day\nRelease architecture\nService healthy"
        );
        assert_eq!(payloads[0]["link_preview_options"]["is_disabled"], true);
    }

    #[test]
    fn telegram_rich_renderer_splits_fallback_on_utf16_boundaries() {
        let content = "🧭".repeat(2_100);
        let payloads = render_telegram_message_payloads(9, &content, &[])
            .expect("bounded Unicode content should render");
        let chunks = payloads
            .iter()
            .map(|payload| payload["text"].as_str().expect("text field"))
            .collect::<Vec<_>>();

        assert_eq!(chunks.concat(), content);
        assert_eq!(chunks.len(), 2);
        assert!(
            chunks
                .iter()
                .all(|chunk| chunk.encode_utf16().count() <= 4_096)
        );
    }

    #[test]
    fn telegram_rich_renderer_keeps_text_literal_and_does_not_resolve_artifacts() {
        let id = Uuid::from_u128(0x9876);
        let alt = "Literal @everyone *markup* https://assets.example.invalid/a.png";
        let blocks = [RichMessageBlock::Image {
            artifact_id: id,
            alt_text: alt.into(),
        }];
        let payloads = render_telegram_message_payloads(3, "Text <tag>", &blocks)
            .expect("valid image fallback should render");
        let payload = &payloads[0];
        let encoded = serde_json::to_string(payload).expect("payload is JSON");

        assert_eq!(payload["text"], format!("Text <tag>\n{alt}"));
        assert!(payload.get("parse_mode").is_none());
        assert!(payload.get("entities").is_none());
        assert!(payload.get("photo").is_none());
        assert!(!encoded.contains(&id.to_string()));
        assert!(!encoded.contains("image_url"));
        assert!(!encoded.contains("attachment://"));
    }

    #[test]
    fn telegram_rich_renderer_is_deterministic_and_bounded_at_core_message_limit() {
        let content = "x".repeat(MAX_COLLABORATION_MESSAGE_CONTENT_BYTES);
        let blocks = (0..8)
            .map(|_| RichMessageBlock::Image {
                artifact_id: Uuid::from_u128(0x1234),
                alt_text: "a".repeat(512),
            })
            .collect::<Vec<_>>();
        let first = render_telegram_message_payloads(11, &content, &blocks).unwrap();
        let second = render_telegram_message_payloads(11, &content, &blocks).unwrap();

        assert_eq!(first, second);
        assert_eq!(first.len(), MAX_TELEGRAM_RICH_PAYLOADS);
        assert!(first.iter().all(|payload| {
            payload["text"]
                .as_str()
                .is_some_and(|text| text.encode_utf16().count() <= 4_096)
        }));
        let invalid = [RichMessageBlock::CustomElement {
            alt_text: "invalid\u{7}alt".into(),
            element: RichCustomElement::KeyValueList {
                title: "Status".into(),
                rows: vec![RichKeyValue {
                    key: "state".into(),
                    value: "ready".into(),
                }],
            },
        }];
        assert!(render_telegram_message_payloads(11, &content, &invalid).is_err());
    }
}
