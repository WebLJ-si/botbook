use botbook_channels::{
    discord_rich::render_discord_message_payloads, slack_rich::render_slack_message_payload,
};
use botbook_core::{
    MAX_COLLABORATION_MESSAGE_CONTENT_BYTES, RenderedRichMessage, RichMessageBlock,
    RichMessageChannel, Uuid, render_rich_message,
};
use serde_json::Value;

const MAX_RENDER_BYTES: usize = 128 * 1024;

fn slack_payload(content: &str, blocks: &[RichMessageBlock]) -> (Vec<u8>, Value) {
    let bytes = render_slack_message_payload(content, blocks).expect("contract fixture is valid");
    let value = serde_json::from_slice(&bytes).expect("Slack serializer emits JSON");
    (bytes, value)
}

fn discord_payloads(content: &str, blocks: &[RichMessageBlock]) -> (Vec<Vec<u8>>, Vec<Value>) {
    let bytes =
        render_discord_message_payloads(content, blocks).expect("contract fixture is valid");
    let values = bytes
        .iter()
        .map(|payload| serde_json::from_slice(payload).expect("Discord serializer emits JSON"))
        .collect();
    (bytes, values)
}

fn expected_text_fallback(content: &str, blocks: &[RichMessageBlock]) -> String {
    let rendered = render_rich_message(RichMessageChannel::Discord, content, blocks)
        .expect("shared contract fixture is valid");
    let RenderedRichMessage::TextFallback(fallback) = rendered else {
        panic!("text-only channel adapters must use the shared fallback");
    };
    fallback
}

fn slack_section_text(payload: &Value) -> Vec<&str> {
    payload["blocks"]
        .as_array()
        .expect("Slack payload has sections")
        .iter()
        .map(|block| {
            assert_eq!(block["type"], "section");
            assert_eq!(block["text"]["type"], "plain_text");
            block["text"]["text"]
                .as_str()
                .expect("section carries plain text")
        })
        .collect()
}

#[test]
fn both_adapters_preserve_bounded_unicode_fallback() {
    let content = "🧭".repeat(3_001);
    let expected = expected_text_fallback(&content, &[]);
    let (_, slack) = slack_payload(&content, &[]);
    let (discord_bytes, discord) = discord_payloads(&content, &[]);

    assert_eq!(slack["text"], expected);
    let slack_sections = slack_section_text(&slack);
    assert_eq!(slack_sections.concat(), expected);
    assert!(
        slack_sections
            .iter()
            .all(|section| section.encode_utf16().count() <= 3_000)
    );

    let discord_chunks = discord
        .iter()
        .map(|message| message["content"].as_str().expect("text chunk"))
        .collect::<Vec<_>>();
    assert_eq!(discord_chunks.concat(), expected);
    assert!(
        discord_chunks
            .iter()
            .all(|chunk| chunk.chars().count() <= 2_000)
    );
    assert!(
        discord_bytes
            .iter()
            .all(|payload| payload.len() <= MAX_RENDER_BYTES)
    );
}

#[test]
fn both_adapters_disable_untrusted_mentions() {
    let content = "literal @everyone <!channel> <@123> *not markup*";
    let (_, slack) = slack_payload(content, &[]);
    let (_, discord) = discord_payloads(content, &[]);

    assert_eq!(
        slack["text"],
        "literal @everyone &lt;!channel&gt; &lt;@123&gt; *not markup*"
    );
    assert_eq!(slack_section_text(&slack), vec![content]);
    assert_eq!(slack["mrkdwn"], false);
    assert_eq!(slack["parse"], "none");
    assert_eq!(slack["link_names"], false);
    assert_eq!(slack["unfurl_links"], false);
    assert_eq!(slack["unfurl_media"], false);

    assert_eq!(discord.len(), 1);
    assert_eq!(discord[0]["content"], content);
    assert_eq!(
        discord[0]["allowed_mentions"]["parse"],
        serde_json::json!([])
    );
}

#[test]
fn both_adapters_keep_image_alt_text_without_artifact_url_resolution() {
    let artifact_id = Uuid::from_u128(0x1234);
    let alt_text = "Private diagram: https://assets.example.invalid/secret.png";
    let blocks = [RichMessageBlock::Image {
        artifact_id,
        alt_text: alt_text.into(),
    }];
    let expected = expected_text_fallback("Overview", &blocks);
    let (slack_bytes, slack) = slack_payload("Overview", &blocks);
    let (discord_bytes, discord) = discord_payloads("Overview", &blocks);

    assert_eq!(slack["text"], expected);
    assert!(
        slack_section_text(&slack)
            .iter()
            .any(|section| section.contains(alt_text))
    );
    assert_eq!(discord.len(), 1);
    assert!(discord[0]["content"].as_str().unwrap().contains(alt_text));
    assert!(discord[0].get("embeds").is_none());

    for serialized in [
        String::from_utf8(slack_bytes).expect("JSON is UTF-8"),
        String::from_utf8(discord_bytes[0].clone()).expect("JSON is UTF-8"),
    ] {
        assert!(!serialized.contains(&artifact_id.to_string()));
        assert!(!serialized.contains("image_url"));
        assert!(!serialized.contains("attachment://"));
        assert!(!serialized.contains("\"files\""));
    }
}

#[test]
fn both_adapters_are_deterministic_and_bounded_at_the_core_message_cap() {
    let content = "🧪".repeat(MAX_COLLABORATION_MESSAGE_CONTENT_BYTES / "🧪".len());
    let (slack_first_bytes, slack_first) = slack_payload(&content, &[]);
    let (slack_second_bytes, _) = slack_payload(&content, &[]);
    let (discord_first_bytes, discord_first) = discord_payloads(&content, &[]);
    let (discord_second_bytes, _) = discord_payloads(&content, &[]);

    assert_eq!(content.len(), MAX_COLLABORATION_MESSAGE_CONTENT_BYTES);
    assert_eq!(slack_first_bytes, slack_second_bytes);
    assert_eq!(discord_first_bytes, discord_second_bytes);
    assert!(slack_first_bytes.len() <= MAX_RENDER_BYTES);
    assert!(slack_first["blocks"].as_array().unwrap().len() <= 50);
    assert!(discord_first.len() <= 32);
    assert!(
        discord_first_bytes
            .iter()
            .all(|payload| payload.len() <= MAX_RENDER_BYTES)
    );
    assert!(
        discord_first
            .iter()
            .all(|message| message["embeds"].as_array().map_or(0, Vec::len) <= 10)
    );

    let oversized = format!("{}x", "x".repeat(MAX_COLLABORATION_MESSAGE_CONTENT_BYTES));
    assert!(render_slack_message_payload(&oversized, &[]).is_err());
    assert!(render_discord_message_payloads(&oversized, &[]).is_err());
}

#[test]
fn both_adapters_reject_invalid_shared_contract_values() {
    let invalid = [RichMessageBlock::Image {
        artifact_id: Uuid::nil(),
        alt_text: "invalid\u{7}alt".into(),
    }];
    assert!(render_slack_message_payload("Overview", &invalid).is_err());
    assert!(render_discord_message_payloads("Overview", &invalid).is_err());
}
