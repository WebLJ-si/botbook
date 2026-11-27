use io_imap::{
    codec::fragmentizer::Fragmentizer,
    coroutine::{ImapCoroutine, ImapCoroutineState, ImapYield},
    rfc3501::{
        fetch_stream::{
            ImapMessageFetchStream, ImapMessageFetchStreamOptions, ImapMessageFetchStreamYield,
        },
        search::{ImapMessageSearch, ImapMessageSearchOptions},
        select::{ImapMailboxSelect, ImapMailboxSelectOptions},
    },
    session::{ImapSessionOpen, ImapSessionOpenYield, ImapSessionTransport},
    types::{core::Vec1, search::SearchKey, sequence::SequenceSet},
};
use io_sasl::{mechanism::Sasl, rfc4616::plain::SaslPlainCreds};
use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, IsCa, KeyPair, KeyUsagePurpose};
use std::{net::SocketAddr, num::NonZeroU32, sync::Once, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::watch,
    task::JoinHandle,
    time::timeout,
};
use tokio_rustls::{
    TlsAcceptor, TlsConnector,
    rustls::{
        ClientConfig, RootCertStore, ServerConfig,
        pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName},
    },
};

const DNS_NAME: &str = "imap.fixture.invalid";
const FIXTURE_TIMEOUT: Duration = Duration::from_secs(3);
const FIXTURE_LINE_CAP: usize = 4096;
const FIXTURE_READ_CHUNK: usize = 2048;

#[derive(Clone)]
struct Scenario {
    reject_auth: bool,
    hold_greeting: bool,
    omit_uidvalidity: bool,
    uidvalidity: u32,
    uids: Vec<u32>,
    raw_message: Vec<u8>,
    announce_oversize: bool,
}

impl Scenario {
    fn valid_message() -> Self {
        Self {
            reject_auth: false,
            hold_greeting: false,
            omit_uidvalidity: false,
            uidvalidity: 77,
            uids: vec![13],
            raw_message: b"From: sender@example.test\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nhello from loopback\r\n".to_vec(),
            announce_oversize: false,
        }
    }
}

#[derive(Default)]
struct ServerTrace {
    authenticated: bool,
    selected: bool,
    searched: bool,
    fetched: bool,
    body_sent: bool,
}

struct LocalServer {
    address: SocketAddr,
    task: JoinHandle<std::result::Result<ServerTrace, ()>>,
    tls_ready: Arc<tokio::sync::Notify>,
    progress: Arc<Mutex<&'static str>>,
    last_command: Arc<Mutex<String>>,
}

struct Certificates {
    ca: CertificateDer<'static>,
    server: Arc<ServerConfig>,
}

fn generated_certificates(host: &str) -> Certificates {
    static INSTALL_RING_PROVIDER: Once = Once::new();
    INSTALL_RING_PROVIDER.call_once(|| {
        let _ = tokio_rustls::rustls::crypto::ring::default_provider().install_default();
    });
    let ca_key = KeyPair::generate().expect("fixture CA key generation succeeds");
    let mut ca_params = CertificateParams::default();
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca_params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let ca = CertifiedIssuer::self_signed(ca_params, ca_key)
        .expect("fixture CA certificate generation succeeds");

    let server_key = KeyPair::generate().expect("fixture server key generation succeeds");
    let mut server_params =
        CertificateParams::new(vec![host.to_owned()]).expect("fixture DNS SAN is valid");
    server_params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    let server_cert = server_params
        .signed_by(&server_key, &ca)
        .expect("fixture server certificate signs with generated CA");
    let cert_chain = vec![server_cert.der().clone()];
    let private_key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(server_key.serialize_der()));
    let server = ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(cert_chain, private_key)
        .expect("fixture server identity is valid");
    Certificates {
        ca: ca.der().clone(),
        server: Arc::new(server),
    }
}

fn client_config(ca: CertificateDer<'static>) -> Arc<ClientConfig> {
    let mut roots = RootCertStore::empty();
    roots.add(ca).expect("fixture CA is a valid trust anchor");
    Arc::new(
        ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
}

async fn start_local_server(config: Arc<ServerConfig>, scenario: Scenario) -> LocalServer {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("loopback IMAP server binds an ephemeral port");
    let address = listener.local_addr().expect("fixture has a local address");
    let tls_ready = Arc::new(tokio::sync::Notify::new());
    let server_ready = tls_ready.clone();
    let progress = Arc::new(Mutex::new("accepting"));
    let server_progress = progress.clone();
    let last_command = Arc::new(Mutex::new(String::new()));
    let server_last_command = last_command.clone();
    let task = tokio::spawn(async move {
        timeout(FIXTURE_TIMEOUT, async move {
            let (socket, peer) = listener.accept().await.map_err(|_| ())?;
            if !peer.ip().is_loopback() {
                return Err(());
            }
            let acceptor = TlsAcceptor::from(config);
            let mut stream = acceptor.accept(socket).await.map_err(|_| ())?;
            *server_progress.lock().unwrap() = "tls_ready";
            server_ready.notify_one();
            if scenario.hold_greeting {
                let mut byte = [0_u8; 1];
                loop {
                    match stream.read(&mut byte).await {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                }
                return Ok(ServerTrace::default());
            }
            stream
                .write_all(b"* OK [CAPABILITY IMAP4REV1 AUTH=PLAIN] fixture\r\n")
                .await
                .map_err(|_| ())?;

            let mut trace = ServerTrace::default();
            let (tag, command) = read_command_line(&mut stream).await?;
            *server_last_command.lock().unwrap() = command.clone();
            *server_progress.lock().unwrap() = "auth_command";
            if !command.eq_ignore_ascii_case("AUTHENTICATE PLAIN") {
                return Err(());
            }
            stream.write_all(b"+\r\n").await.map_err(|_| ())?;
            let _sasl_response = read_crlf_line(&mut stream).await?;
            *server_progress.lock().unwrap() = "sasl_response";
            if scenario.reject_auth {
                let reply = format!("{tag} NO [AUTHENTICATIONFAILED] denied\r\n");
                stream.write_all(reply.as_bytes()).await.map_err(|_| ())?;
                return Ok(trace);
            }
            trace.authenticated = true;
            *server_progress.lock().unwrap() = "authenticated";
            let reply = format!("{tag} OK authenticated\r\n");
            stream.write_all(reply.as_bytes()).await.map_err(|_| ())?;

            let (mut tag, mut command) = read_command_line(&mut stream).await?;
            *server_last_command.lock().unwrap() = command.clone();
            if command.eq_ignore_ascii_case("CAPABILITY") {
                let reply = format!(
                    "* CAPABILITY IMAP4REV1 AUTH=PLAIN\r\n{tag} OK CAPABILITY completed\r\n"
                );
                stream.write_all(reply.as_bytes()).await.map_err(|_| ())?;
                (tag, command) = read_command_line(&mut stream).await?;
                *server_last_command.lock().unwrap() = command.clone();
            }
            *server_progress.lock().unwrap() = "select_command";
            if !command.to_ascii_uppercase().starts_with("SELECT INBOX") {
                return Err(());
            }
            trace.selected = true;
            if scenario.omit_uidvalidity {
                let reply = format!("{tag} OK SELECT completed\r\n");
                stream.write_all(reply.as_bytes()).await.map_err(|_| ())?;
                return Ok(trace);
            }
            let reply = format!(
                "* OK [UIDVALIDITY {}] selected mailbox\r\n{tag} OK SELECT completed\r\n",
                scenario.uidvalidity
            );
            stream.write_all(reply.as_bytes()).await.map_err(|_| ())?;
            *server_progress.lock().unwrap() = "selected";
            if scenario.uidvalidity != 77 {
                return Ok(trace);
            }

            let (tag, command) = read_command_line(&mut stream).await?;
            *server_last_command.lock().unwrap() = command.clone();
            *server_progress.lock().unwrap() = "search_command";
            if !command.to_ascii_uppercase().starts_with("UID SEARCH UID ") {
                return Err(());
            }
            trace.searched = true;
            let matches = scenario
                .uids
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(" ");
            let reply = format!("* SEARCH {matches}\r\n{tag} OK SEARCH completed\r\n");
            stream.write_all(reply.as_bytes()).await.map_err(|_| ())?;
            *server_progress.lock().unwrap() = "searched";

            if let Some(uid) = scenario.uids.first().copied() {
                let (tag, command) = read_command_line(&mut stream).await?;
                *server_last_command.lock().unwrap() = command.clone();
                *server_progress.lock().unwrap() = "fetch_command";
                let expected = format!("UID FETCH {uid} ");
                if !command.to_ascii_uppercase().starts_with(&expected) {
                    return Err(());
                }
                trace.fetched = true;
                if scenario.announce_oversize {
                    let announced = MAX_FETCH_BYTES + 1;
                    let prefix = format!("* 1 FETCH (UID {uid} BODY[] {{{announced}}}\r\n");
                    stream.write_all(prefix.as_bytes()).await.map_err(|_| ())?;
                    // The bounded client must reject the announced literal and close before any
                    // body byte is sent or retained.
                    return Ok(trace);
                }
                let prefix = format!(
                    "* 1 FETCH (UID {uid} BODY[] {{{}}}\r\n",
                    scenario.raw_message.len()
                );
                stream.write_all(prefix.as_bytes()).await.map_err(|_| ())?;
                stream
                    .write_all(&scenario.raw_message)
                    .await
                    .map_err(|_| ())?;
                trace.body_sent = true;
                let suffix = format!(")\r\n{tag} OK FETCH completed\r\n");
                stream.write_all(suffix.as_bytes()).await.map_err(|_| ())?;
                *server_progress.lock().unwrap() = "fetched";
            }
            Ok(trace)
        })
        .await
        .map_err(|_| ())?
    });
    LocalServer {
        address,
        task,
        tls_ready,
        progress,
        last_command,
    }
}

async fn read_command_line<S>(stream: &mut S) -> std::result::Result<(String, String), ()>
where
    S: AsyncRead + Unpin,
{
    let line = read_crlf_line(stream).await?;
    let (tag, command) = line.split_once(' ').ok_or(())?;
    Ok((tag.to_owned(), command.to_owned()))
}

async fn read_crlf_line<S>(stream: &mut S) -> std::result::Result<String, ()>
where
    S: AsyncRead + Unpin,
{
    // Read one octet at a time so the fixture never buffers beyond its strict line cap and does
    // not accidentally discard a following pipelined command.
    let mut line = Vec::with_capacity(128);
    loop {
        let mut byte = [0_u8; 1];
        let count = stream.read(&mut byte).await.map_err(|_| ())?;
        if count == 0 || line.len() >= FIXTURE_LINE_CAP {
            return Err(());
        }
        if byte[0] == b'\n' {
            if line.last() != Some(&b'\r') {
                return Err(());
            }
            line.pop();
            return String::from_utf8(line).map_err(|_| ());
        }
        line.push(byte[0]);
    }
}

struct LoopbackImapConnector {
    address: SocketAddr,
    tls_config: Arc<ClientConfig>,
}

impl MailboxConnector for LoopbackImapConnector {
    type Session = IoImapSession;

    async fn connect(
        &self,
        rule: &MailWorkerRule,
        budget: &mut ProtocolBudget,
    ) -> Result<Self::Session> {
        if !self.address.ip().is_loopback() || rule.port != rule.transport.port() {
            return Err(Error::ChannelUnavailable);
        }
        let credentials = SaslPlainCreds {
            authzid: None,
            authcid: rule.username.clone(),
            passwd: secrecy::SecretString::from(rule.credential.expose().to_owned()),
        };
        let mut open = ImapSessionOpen::new(
            ImapSessionTransport::Tls {
                host: rule.host.clone(),
                port: rule.port,
            },
            Some(Sasl::Plain(credentials)),
            io_imap::session::ImapSessionOpenOptions {
                sasl_ir: Some(false),
                ..Default::default()
            },
        );
        let mut fragmentizer =
            Fragmentizer::new(u32::try_from(MAX_HANDSHAKE_BYTES).map_err(|_| Error::InvalidInput)?);
        let mut stream = None;
        let mut pending = None;
        let mut tag_number = 0_u32;
        let mut written = 0_usize;
        loop {
            let input = pending.take();
            match open.resume(&mut fragmentizer, input.as_deref()) {
                ImapCoroutineState::Complete(Ok(_)) => {
                    return Ok(IoImapSession {
                        stream: stream.ok_or(Error::ChannelUnavailable)?,
                        fragmentizer,
                        tag_number,
                        written,
                    });
                }
                ImapCoroutineState::Complete(Err(_)) => return Err(Error::ChannelUnavailable),
                ImapCoroutineState::Yielded(ImapSessionOpenYield::WantsTlsConnect {
                    host,
                    port,
                }) => {
                    if host != rule.host || port != rule.port {
                        return Err(Error::ChannelUnavailable);
                    }
                    // The socket destination is always the fixture's previously bound loopback
                    // address. `host` is used only as the TLS certificate name; DNS is not used.
                    let socket = TcpStream::connect(self.address)
                        .await
                        .map_err(|_| Error::ChannelUnavailable)?;
                    let name = ServerName::try_from(host.as_str())
                        .map_err(|_| Error::ChannelUnavailable)?
                        .to_owned();
                    let connector = TlsConnector::from(self.tls_config.clone());
                    stream = Some(
                        connector
                            .connect(name, socket)
                            .await
                            .map_err(|_| Error::ChannelUnavailable)?,
                    );
                }
                ImapCoroutineState::Yielded(ImapSessionOpenYield::WantsTag) => {
                    tag_number = tag_number.checked_add(1).ok_or(Error::ChannelUnavailable)?;
                    pending = Some(format!("T{tag_number}").into_bytes());
                }
                ImapCoroutineState::Yielded(ImapSessionOpenYield::WantsRead) => {
                    let tls = stream.as_mut().ok_or(Error::ChannelUnavailable)?;
                    pending = Some(read_bounded(tls, budget).await?);
                }
                ImapCoroutineState::Yielded(ImapSessionOpenYield::WantsWrite(bytes)) => {
                    written = written
                        .checked_add(bytes.len())
                        .filter(|size| *size <= MAX_HANDSHAKE_BYTES)
                        .ok_or(Error::ChannelUnavailable)?;
                    stream
                        .as_mut()
                        .ok_or(Error::ChannelUnavailable)?
                        .write_all(&bytes)
                        .await
                        .map_err(|_| Error::ChannelUnavailable)?;
                }
                ImapCoroutineState::Yielded(
                    ImapSessionOpenYield::WantsTcpConnect { .. }
                    | ImapSessionOpenYield::WantsUnixConnect(_)
                    | ImapSessionOpenYield::WantsTlsUpgrade,
                ) => return Err(Error::ChannelUnavailable),
            }
        }
    }
}

struct IoImapSession {
    stream: tokio_rustls::client::TlsStream<TcpStream>,
    fragmentizer: Fragmentizer,
    tag_number: u32,
    written: usize,
}

impl IoImapSession {
    async fn command<C>(
        &mut self,
        coroutine: &mut C,
        budget: &mut ProtocolBudget,
    ) -> Result<C::Return>
    where
        C: ImapCoroutine<Yield = ImapYield>,
    {
        let mut pending = None;
        loop {
            let input = pending.take();
            match coroutine.resume(&mut self.fragmentizer, input.as_deref()) {
                ImapCoroutineState::Complete(output) => return Ok(output),
                ImapCoroutineState::Yielded(ImapYield::WantsTag) => {
                    self.tag_number = self
                        .tag_number
                        .checked_add(1)
                        .ok_or(Error::ChannelUnavailable)?;
                    pending = Some(format!("T{}", self.tag_number).into_bytes());
                }
                ImapCoroutineState::Yielded(ImapYield::WantsRead) => {
                    pending = Some(read_bounded(&mut self.stream, budget).await?);
                }
                ImapCoroutineState::Yielded(ImapYield::WantsWrite(bytes)) => {
                    self.written = self
                        .written
                        .checked_add(bytes.len())
                        .filter(|size| *size <= MAX_HANDSHAKE_BYTES)
                        .ok_or(Error::ChannelUnavailable)?;
                    self.stream
                        .write_all(&bytes)
                        .await
                        .map_err(|_| Error::ChannelUnavailable)?;
                }
            }
        }
    }
}

async fn read_bounded<S>(stream: &mut S, budget: &mut ProtocolBudget) -> Result<Vec<u8>>
where
    S: AsyncRead + Unpin,
{
    let maximum = budget
        .next_read_limit()?
        .min(MAX_PROTOCOL_FRAME_BYTES)
        .min(FIXTURE_READ_CHUNK);
    let mut buffer = vec![0; maximum];
    let count = stream
        .read(&mut buffer)
        .await
        .map_err(|_| Error::ChannelUnavailable)?;
    if count == 0 {
        return Err(Error::ChannelUnavailable);
    }
    budget.record_read(count)?;
    buffer.truncate(count);
    Ok(buffer)
}

impl MailboxSession for IoImapSession {
    async fn select_mailbox(
        &mut self,
        mailbox: &str,
        budget: &mut ProtocolBudget,
    ) -> Result<MailboxEpoch> {
        let mut select = ImapMailboxSelect::new(
            mailbox
                .to_owned()
                .try_into()
                .map_err(|_| Error::InvalidInput)?,
            ImapMailboxSelectOptions::default(),
        );
        let output = self
            .command(&mut select, budget)
            .await?
            .map_err(|_| Error::ChannelUnavailable)?;
        Ok(MailboxEpoch {
            uidvalidity: output
                .data
                .uid_validity
                .ok_or(Error::ChannelUnavailable)?
                .get(),
        })
    }

    async fn search_uids_after(
        &mut self,
        after_uid: u32,
        limit: usize,
        budget: &mut ProtocolBudget,
    ) -> Result<Vec<u32>> {
        if limit == 0 || limit > MAX_UIDS_PER_SEARCH {
            return Err(Error::InvalidInput);
        }
        let Some(start) = after_uid.checked_add(1).and_then(NonZeroU32::new) else {
            return Ok(Vec::new());
        };
        let set_text = format!("{}:*", start.get());
        let set = SequenceSet::try_from(set_text.as_str()).map_err(|_| Error::InvalidInput)?;
        let criteria =
            Vec1::try_from(vec![SearchKey::Uid(set)]).map_err(|_| Error::InvalidInput)?;
        let mut search = ImapMessageSearch::new(criteria, ImapMessageSearchOptions { uid: true });
        let output = self
            .command(&mut search, budget)
            .await?
            .map_err(|_| Error::ChannelUnavailable)?;
        Ok(output
            .data
            .into_iter()
            .take(limit.saturating_add(1))
            .map(NonZeroU32::get)
            .collect())
    }

    async fn fetch_uid(
        &mut self,
        uid: u32,
        budget: &mut ProtocolBudget,
        sink: &mut BoundedBytes,
    ) -> Result<()> {
        let uid = NonZeroU32::new(uid).ok_or(Error::InvalidInput)?;
        let mut fetch = ImapMessageFetchStream::new(
            uid,
            ImapMessageFetchStreamOptions {
                uid: true,
                max_literal_len: u32::try_from(MAX_FETCH_BYTES).map_err(|_| Error::InvalidInput)?,
                size: None,
            },
        );
        let mut pending = None;
        loop {
            let input = pending.take();
            match fetch.resume(&mut self.fragmentizer, input.as_deref()) {
                ImapCoroutineState::Complete(Ok(())) => return Ok(()),
                ImapCoroutineState::Complete(Err(_)) => return Err(Error::ChannelUnavailable),
                ImapCoroutineState::Yielded(ImapMessageFetchStreamYield::WantsTag) => {
                    self.tag_number = self
                        .tag_number
                        .checked_add(1)
                        .ok_or(Error::ChannelUnavailable)?;
                    pending = Some(format!("T{}", self.tag_number).into_bytes());
                }
                ImapCoroutineState::Yielded(ImapMessageFetchStreamYield::WantsRead) => {
                    pending = Some(read_bounded(&mut self.stream, budget).await?);
                }
                ImapCoroutineState::Yielded(ImapMessageFetchStreamYield::WantsWrite(bytes)) => {
                    self.written = self
                        .written
                        .checked_add(bytes.len())
                        .filter(|size| *size <= MAX_HANDSHAKE_BYTES)
                        .ok_or(Error::ChannelUnavailable)?;
                    self.stream
                        .write_all(&bytes)
                        .await
                        .map_err(|_| Error::ChannelUnavailable)?;
                }
                ImapCoroutineState::Yielded(ImapMessageFetchStreamYield::BodyChunk(bytes)) => {
                    sink.push(&bytes)?;
                }
                ImapCoroutineState::Yielded(ImapMessageFetchStreamYield::WantsStream { len }) => {
                    let mut remaining = usize::try_from(len).map_err(|_| Error::InvalidInput)?;
                    let mut buffer = vec![0_u8; FIXTURE_READ_CHUNK];
                    while remaining > 0 {
                        let capacity = remaining.min(budget.next_read_limit()?).min(buffer.len());
                        let count = self
                            .stream
                            .read(&mut buffer[..capacity])
                            .await
                            .map_err(|_| Error::ChannelUnavailable)?;
                        if count == 0 {
                            return Err(Error::ChannelUnavailable);
                        }
                        budget.record_read(count)?;
                        sink.push(&buffer[..count])?;
                        remaining -= count;
                    }
                }
            }
        }
    }
}

#[tokio::test]
async fn local_imap_tls_worker_dispatches_mail_to_room() {
    let certs = generated_certificates(DNS_NAME);
    let server = start_local_server(certs.server, Scenario::valid_message()).await;
    let fixture = mailbox_fixture_at(DNS_NAME);
    let connector = LoopbackImapConnector {
        address: server.address,
        tls_config: client_config(certs.ca),
    };
    let (_sender, mut stop) = watch::channel(false);

    let outcome = poll_once(
        &fixture.store,
        fixture.org,
        fixture.rule_id,
        &connector,
        &mut stop,
    )
    .await;
    assert_eq!(
        outcome.unwrap_or_else(|error| panic!(
            "worker returned {error}; fixture reached {} on command {:?}",
            *server.progress.lock().unwrap(),
            *server.last_command.lock().unwrap()
        )),
        PollOutcome::Delivered { uid: 13 }
    );
    let trace = timeout(FIXTURE_TIMEOUT, server.task)
        .await
        .expect("IMAP server finishes after client closes")
        .expect("fixture task joins")
        .expect("fixture protocol is valid");
    assert!(trace.authenticated && trace.selected && trace.searched && trace.fetched);

    let db = fixture.store.open(fixture.org).unwrap();
    let actor = db.authenticate(&fixture.owner_token).unwrap();
    let rule = db.mail_rules(&actor).unwrap().remove(0);
    assert_eq!(rule.cursor_uid, 13);
    let messages = db
        .room_messages(&actor, fixture.room_id, None, 10)
        .unwrap()
        .messages;
    assert_eq!(messages.len(), 1);
    assert!(matches!(
        &messages[0].author,
        botbook_core::collaboration::CollaborationAuthor::Mail { .. }
    ));
    assert!(messages[0].content.ends_with("hello from loopback\r\n"));
    db.verify_audit().unwrap();
}

#[tokio::test]
async fn local_imap_tls_rejects_wrong_certificate_hostname_before_dispatch() {
    let certs = generated_certificates(DNS_NAME);
    let server = start_local_server(certs.server, Scenario::valid_message()).await;
    let fixture = mailbox_fixture_at("wrong.fixture.invalid");
    let connector = LoopbackImapConnector {
        address: server.address,
        tls_config: client_config(certs.ca),
    };
    let (_sender, mut stop) = watch::channel(false);

    assert!(
        poll_once(
            &fixture.store,
            fixture.org,
            fixture.rule_id,
            &connector,
            &mut stop,
        )
        .await
        .is_err()
    );
    let server_result = timeout(FIXTURE_TIMEOUT, server.task)
        .await
        .expect("TLS hostname rejection closes the fixture session")
        .expect("fixture task joins");
    assert!(server_result.is_err());
    let db = fixture.store.open(fixture.org).unwrap();
    let actor = db.authenticate(&fixture.owner_token).unwrap();
    assert_eq!(db.mail_rules(&actor).unwrap()[0].cursor_uid, 12);
    assert!(
        db.room_messages(&actor, fixture.room_id, None, 10)
            .unwrap()
            .messages
            .is_empty()
    );
}

#[tokio::test]
async fn local_imap_worker_cancellation_during_greeting_closes_socket_and_keeps_cursor() {
    let certs = generated_certificates(DNS_NAME);
    let mut scenario = Scenario::valid_message();
    scenario.hold_greeting = true;
    let server = start_local_server(certs.server, scenario).await;
    let fixture = mailbox_fixture_at(DNS_NAME);
    let connector = LoopbackImapConnector {
        address: server.address,
        tls_config: client_config(certs.ca),
    };
    let (stop_sender, mut stop) = watch::channel(false);
    let store = fixture.store.clone();
    let org = fixture.org;
    let rule_id = fixture.rule_id;
    let polling =
        tokio::spawn(async move { poll_once(&store, org, rule_id, &connector, &mut stop).await });

    timeout(FIXTURE_TIMEOUT, server.tls_ready.notified())
        .await
        .expect("fixture accepted the loopback TLS connection");
    stop_sender
        .send(true)
        .expect("worker cancellation channel remains open");
    assert_eq!(
        timeout(FIXTURE_TIMEOUT, polling)
            .await
            .expect("worker returns promptly after cancellation")
            .expect("worker task joins")
            .unwrap(),
        PollOutcome::Cancelled
    );
    let trace = timeout(FIXTURE_TIMEOUT, server.task)
        .await
        .expect("cancellation closes the TLS socket")
        .expect("fixture task joins")
        .expect("fixture observes the client close");
    assert!(!trace.authenticated && !trace.selected && !trace.fetched);
    let db = fixture.store.open(fixture.org).unwrap();
    let actor = db.authenticate(&fixture.owner_token).unwrap();
    assert_eq!(db.mail_rules(&actor).unwrap()[0].cursor_uid, 12);
    assert!(
        db.room_messages(&actor, fixture.room_id, None, 10)
            .unwrap()
            .messages
            .is_empty()
    );
}

#[tokio::test]
async fn local_imap_auth_rejection_does_not_advance_or_dispatch() {
    let certs = generated_certificates(DNS_NAME);
    let mut scenario = Scenario::valid_message();
    scenario.reject_auth = true;
    let server = start_local_server(certs.server, scenario).await;
    let fixture = mailbox_fixture_at(DNS_NAME);
    let connector = LoopbackImapConnector {
        address: server.address,
        tls_config: client_config(certs.ca),
    };
    let (_sender, mut stop) = watch::channel(false);

    assert!(
        poll_once(
            &fixture.store,
            fixture.org,
            fixture.rule_id,
            &connector,
            &mut stop,
        )
        .await
        .is_err()
    );
    let trace = timeout(FIXTURE_TIMEOUT, server.task)
        .await
        .expect("auth rejection closes the fixture session")
        .expect("fixture task joins");
    assert!(trace.is_ok());
    let db = fixture.store.open(fixture.org).unwrap();
    let actor = db.authenticate(&fixture.owner_token).unwrap();
    assert_eq!(db.mail_rules(&actor).unwrap()[0].cursor_uid, 12);
    assert!(
        db.room_messages(&actor, fixture.room_id, None, 10)
            .unwrap()
            .messages
            .is_empty()
    );
}

#[tokio::test]
async fn local_imap_uidvalidity_change_fails_before_search_or_dispatch() {
    let certs = generated_certificates(DNS_NAME);
    let mut scenario = Scenario::valid_message();
    scenario.uidvalidity = 78;
    let server = start_local_server(certs.server, scenario).await;
    let fixture = mailbox_fixture_at(DNS_NAME);
    let connector = LoopbackImapConnector {
        address: server.address,
        tls_config: client_config(certs.ca),
    };
    let (_sender, mut stop) = watch::channel(false);

    assert!(matches!(
        poll_once(
            &fixture.store,
            fixture.org,
            fixture.rule_id,
            &connector,
            &mut stop
        )
        .await,
        Err(Error::Conflict)
    ));
    let trace = timeout(FIXTURE_TIMEOUT, server.task)
        .await
        .expect("fixture closes after SELECT")
        .expect("fixture task joins")
        .expect("fixture protocol is valid");
    assert!(trace.selected);
    assert!(!trace.searched && !trace.fetched);
    let db = fixture.store.open(fixture.org).unwrap();
    let actor = db.authenticate(&fixture.owner_token).unwrap();
    assert_eq!(db.mail_rules(&actor).unwrap()[0].cursor_uid, 12);
    assert!(
        db.room_messages(&actor, fixture.room_id, None, 10)
            .unwrap()
            .messages
            .is_empty()
    );
}

#[tokio::test]
async fn local_imap_malformed_select_response_fails_before_search_or_dispatch() {
    let certs = generated_certificates(DNS_NAME);
    let mut scenario = Scenario::valid_message();
    scenario.omit_uidvalidity = true;
    let server = start_local_server(certs.server, scenario).await;
    let fixture = mailbox_fixture_at(DNS_NAME);
    let connector = LoopbackImapConnector {
        address: server.address,
        tls_config: client_config(certs.ca),
    };
    let (_sender, mut stop) = watch::channel(false);

    assert!(
        poll_once(
            &fixture.store,
            fixture.org,
            fixture.rule_id,
            &connector,
            &mut stop,
        )
        .await
        .is_err()
    );
    let trace = timeout(FIXTURE_TIMEOUT, server.task)
        .await
        .expect("fixture closes after the malformed SELECT response")
        .expect("fixture task joins")
        .expect("fixture protocol is valid");
    assert!(trace.selected);
    assert!(!trace.searched && !trace.fetched);
    let db = fixture.store.open(fixture.org).unwrap();
    let actor = db.authenticate(&fixture.owner_token).unwrap();
    assert_eq!(db.mail_rules(&actor).unwrap()[0].cursor_uid, 12);
    assert!(
        db.room_messages(&actor, fixture.room_id, None, 10)
            .unwrap()
            .messages
            .is_empty()
    );
}

#[tokio::test]
async fn local_imap_malformed_message_is_recorded_without_task_creation() {
    let certs = generated_certificates(DNS_NAME);
    let mut scenario = Scenario::valid_message();
    scenario.raw_message = b"this is not an RFC5322 message".to_vec();
    let server = start_local_server(certs.server, scenario).await;
    let fixture = mailbox_fixture_at(DNS_NAME);
    let connector = LoopbackImapConnector {
        address: server.address,
        tls_config: client_config(certs.ca),
    };
    let (_sender, mut stop) = watch::channel(false);

    assert_eq!(
        poll_once(
            &fixture.store,
            fixture.org,
            fixture.rule_id,
            &connector,
            &mut stop
        )
        .await
        .unwrap(),
        PollOutcome::Rejected {
            uid: 13,
            reason: MailReceiptReason::MalformedMime,
        }
    );
    let trace = timeout(FIXTURE_TIMEOUT, server.task)
        .await
        .expect("message fetch completes and client closes")
        .expect("fixture task joins")
        .expect("fixture protocol is valid");
    assert!(trace.fetched && trace.body_sent);
    let db = fixture.store.open(fixture.org).unwrap();
    let actor = db.authenticate(&fixture.owner_token).unwrap();
    assert_eq!(db.mail_rules(&actor).unwrap()[0].cursor_uid, 13);
    assert!(
        db.room_messages(&actor, fixture.room_id, None, 10)
            .unwrap()
            .messages
            .is_empty()
    );
}

#[tokio::test]
async fn local_imap_rejects_oversized_fetch_literal_before_receipt_or_dispatch() {
    let certs = generated_certificates(DNS_NAME);
    let mut scenario = Scenario::valid_message();
    scenario.announce_oversize = true;
    let server = start_local_server(certs.server, scenario).await;
    let fixture = mailbox_fixture_at(DNS_NAME);
    let connector = LoopbackImapConnector {
        address: server.address,
        tls_config: client_config(certs.ca),
    };
    let (_sender, mut stop) = watch::channel(false);

    assert!(
        poll_once(
            &fixture.store,
            fixture.org,
            fixture.rule_id,
            &connector,
            &mut stop,
        )
        .await
        .is_err()
    );
    let trace = timeout(FIXTURE_TIMEOUT, server.task)
        .await
        .expect("client rejects announced literal and closes promptly")
        .expect("fixture task joins")
        .expect("fixture observed the fetch");
    assert!(trace.fetched);
    assert!(!trace.body_sent);
    let db = fixture.store.open(fixture.org).unwrap();
    let actor = db.authenticate(&fixture.owner_token).unwrap();
    assert_eq!(db.mail_rules(&actor).unwrap()[0].cursor_uid, 12);
    assert!(
        db.room_messages(&actor, fixture.room_id, None, 10)
            .unwrap()
            .messages
            .is_empty()
    );
}
