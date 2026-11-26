use std::num::NonZeroU32;

use io_imap::{
    codec::fragmentizer::Fragmentizer,
    coroutine::{ImapCoroutine, ImapCoroutineState},
    rfc3501::fetch_stream::{
        ImapMessageFetchStream, ImapMessageFetchStreamError, ImapMessageFetchStreamOptions,
        ImapMessageFetchStreamYield,
    },
    session::{ImapSessionOpen, ImapSessionOpenYield, ImapSessionTransport},
    types::response::Capability,
};
use io_sasl::mechanism::Sasl;

#[test]
fn io_imap_capability_discovery_uses_scripted_greeting_without_opening_network() {
    let transport = ImapSessionTransport::Tcp {
        host: "mail.test.invalid".to_string(),
        port: 143,
    };
    let mut session = ImapSessionOpen::new(transport, None::<Sasl>, Default::default());
    let mut fragmentizer = Fragmentizer::new(64 * 1024);

    assert!(matches!(
        session.resume(&mut fragmentizer, None),
        ImapCoroutineState::Yielded(ImapSessionOpenYield::WantsTcpConnect { host, port })
            if host == "mail.test.invalid" && port == 143
    ));
    assert!(matches!(
        session.resume(&mut fragmentizer, None),
        ImapCoroutineState::Yielded(ImapSessionOpenYield::WantsRead)
    ));

    // Feed only synthetic protocol bytes. The test intentionally never answers
    // WantsTcpConnect by opening a socket or contacting the configured host.
    let greeting = b"* OK [CAPABILITY IMAP4REV1] test fixture ready\r\n";
    match session.resume(&mut fragmentizer, Some(greeting)) {
        ImapCoroutineState::Complete(Ok(data)) => {
            assert!(!data.pre_authenticated);
            assert_eq!(data.capability, vec![Capability::Imap4Rev1]);
        }
        state => panic!("expected a completed synthetic capability exchange, got {state:?}"),
    }
}

#[test]
fn io_imap_fetch_literal_over_limit_errors_before_body_yield() {
    const LIMIT: u32 = 8;
    let mut fetch = ImapMessageFetchStream::new(
        NonZeroU32::new(1).expect("one is a nonzero UID"),
        ImapMessageFetchStreamOptions {
            uid: true,
            max_literal_len: LIMIT,
            size: None,
        },
    );
    let mut fragmentizer = Fragmentizer::new(1024);

    assert!(matches!(
        fetch.resume(&mut fragmentizer, None),
        ImapCoroutineState::Yielded(ImapMessageFetchStreamYield::WantsTag)
    ));
    match fetch.resume(&mut fragmentizer, Some(b"A1")) {
        ImapCoroutineState::Yielded(ImapMessageFetchStreamYield::WantsWrite(command)) => {
            let command = std::str::from_utf8(&command).expect("IMAP command is ASCII");
            assert!(command.contains("UID FETCH"));
            assert!(command.contains("BODY.PEEK[]"));
        }
        state => panic!("expected a synthetic FETCH command, got {state:?}"),
    }
    assert!(matches!(
        fetch.resume(&mut fragmentizer, None),
        ImapCoroutineState::Yielded(ImapMessageFetchStreamYield::WantsRead)
    ));

    // Sentinel body bytes are present in the synthetic server input so this
    // asserts the announcement is rejected before any body stream yield.
    let response = b"* 1 FETCH (UID 1 BODY[] {9}\r\n123456789)\r\n";
    match fetch.resume(&mut fragmentizer, Some(response)) {
        ImapCoroutineState::Complete(Err(ImapMessageFetchStreamError::LiteralTooLong {
            len: 9,
            max: LIMIT,
        })) => {}
        ImapCoroutineState::Yielded(
            ImapMessageFetchStreamYield::BodyChunk(_)
            | ImapMessageFetchStreamYield::WantsStream { .. },
        ) => panic!("over-limit body bytes must not be yielded to a sink"),
        state => panic!("expected LiteralTooLong before body streaming, got {state:?}"),
    }
}
