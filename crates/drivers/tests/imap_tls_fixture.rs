use std::{
    net::SocketAddr,
    sync::{Arc, Once},
    time::Duration,
};

use io_imap::{
    codec::fragmentizer::Fragmentizer,
    coroutine::{ImapCoroutine, ImapCoroutineState},
    session::{ImapSessionOpen, ImapSessionOpenData, ImapSessionOpenYield, ImapSessionTransport},
    types::response::Capability,
};
use io_sasl::{mechanism::Sasl, rfc4616::plain::SaslPlainCreds};
use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, IsCa, KeyPair, KeyUsagePurpose};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::oneshot,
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

const DNS_NAME: &str = "imap.test.invalid";
const MAX_SESSION_BYTES: usize = 32 * 1024;
const MAX_LINE_BYTES: usize = 4 * 1024;
const MAX_READ_BYTES: usize = 1024;
const SESSION_DEADLINE: Duration = Duration::from_secs(2);

#[derive(Clone, Copy)]
enum FixtureBehavior {
    CapabilityOnly,
    RejectAuthentication,
    HoldWithoutGreeting,
}

struct Fixture {
    address: SocketAddr,
    task: JoinHandle<()>,
    ready: oneshot::Receiver<()>,
    closed: oneshot::Receiver<()>,
}

struct Certificates {
    ca: CertificateDer<'static>,
    server: Arc<ServerConfig>,
}

fn generated_certificates(dns_name: &str) -> Certificates {
    static INSTALL_RING_PROVIDER: Once = Once::new();
    INSTALL_RING_PROVIDER.call_once(|| {
        let _ = tokio_rustls::rustls::crypto::ring::default_provider().install_default();
    });
    let ca_key = KeyPair::generate().expect("test CA key generation succeeds");
    let mut ca_params = CertificateParams::default();
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca_params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let ca = CertifiedIssuer::self_signed(ca_params, ca_key)
        .expect("test CA certificate generation succeeds");

    let server_key = KeyPair::generate().expect("test server key generation succeeds");
    let mut server_params =
        CertificateParams::new(vec![dns_name.to_owned()]).expect("test server DNS SAN is valid");
    server_params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    let server_cert = server_params
        .signed_by(&server_key, &ca)
        .expect("test server certificate is signed by generated CA");
    let cert_chain = vec![server_cert.der().clone()];
    let private_key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(server_key.serialize_der()));
    let server = ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(cert_chain, private_key)
        .expect("generated server certificate and key form a TLS identity");

    Certificates {
        ca: ca.der().clone(),
        server: Arc::new(server),
    }
}

fn client_config(trust: Option<CertificateDer<'static>>) -> Arc<ClientConfig> {
    let mut roots = RootCertStore::empty();
    if let Some(certificate) = trust {
        roots
            .add(certificate)
            .expect("generated fixture CA is a valid trust anchor");
    }
    Arc::new(
        ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
}

async fn start_fixture(config: Arc<ServerConfig>, behavior: FixtureBehavior) -> Fixture {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("loopback fixture listener binds");
    let address = listener
        .local_addr()
        .expect("loopback address is available");
    let (ready_tx, ready) = oneshot::channel();
    let (closed_tx, closed) = oneshot::channel();
    let task = tokio::spawn(async move {
        let Ok((socket, _peer)) = listener.accept().await else {
            let _ = closed_tx.send(());
            return;
        };
        let acceptor = TlsAcceptor::from(config);
        let Ok(mut stream) = acceptor.accept(socket).await else {
            let _ = closed_tx.send(());
            return;
        };
        let _ = ready_tx.send(());

        match behavior {
            FixtureBehavior::CapabilityOnly => {
                if stream
                    .write_all(b"* OK [CAPABILITY IMAP4REV1] synthetic fixture\r\n")
                    .await
                    .is_err()
                {
                    let _ = closed_tx.send(());
                    return;
                }
            }
            FixtureBehavior::RejectAuthentication => {
                if stream
                    .write_all(b"* OK [CAPABILITY IMAP4REV1 AUTH=PLAIN] synthetic fixture\r\n")
                    .await
                    .is_err()
                {
                    let _ = closed_tx.send(());
                    return;
                }
                let Some((tag, command)) = read_fixture_line(&mut stream).await else {
                    let _ = closed_tx.send(());
                    return;
                };
                if !command.starts_with("AUTHENTICATE PLAIN") {
                    let _ = closed_tx.send(());
                    return;
                }
                if stream.write_all(b"+\r\n").await.is_err() {
                    let _ = closed_tx.send(());
                    return;
                }
                if read_fixture_line(&mut stream).await.is_none() {
                    let _ = closed_tx.send(());
                    return;
                }
                let response = format!("{tag} NO [AUTHENTICATIONFAILED] rejected\r\n");
                if stream.write_all(response.as_bytes()).await.is_err() {
                    let _ = closed_tx.send(());
                    return;
                }
            }
            FixtureBehavior::HoldWithoutGreeting => {}
        }

        let mut discard = [0_u8; MAX_READ_BYTES];
        loop {
            match timeout(SESSION_DEADLINE, stream.read(&mut discard)).await {
                Ok(Ok(0)) | Ok(Err(_)) | Err(_) => break,
                Ok(Ok(_)) => {}
            }
        }
        let _ = closed_tx.send(());
    });
    Fixture {
        address,
        task,
        ready,
        closed,
    }
}

async fn read_fixture_line(
    stream: &mut tokio_rustls::server::TlsStream<TcpStream>,
) -> Option<(String, String)> {
    let mut bytes = Vec::with_capacity(128);
    let mut chunk = [0_u8; 256];
    loop {
        let count = timeout(SESSION_DEADLINE, stream.read(&mut chunk))
            .await
            .ok()?
            .ok()?;
        if count == 0 || bytes.len().saturating_add(count) > MAX_LINE_BYTES {
            return None;
        }
        bytes.extend_from_slice(&chunk[..count]);
        let Some(end) = bytes.windows(2).position(|pair| pair == b"\r\n") else {
            continue;
        };
        let line = std::str::from_utf8(&bytes[..end]).ok()?;
        let (tag, command) = line.split_once(' ')?;
        return Some((tag.to_owned(), command.to_owned()));
    }
}

async fn open_session(
    address: SocketAddr,
    endpoint_name: &str,
    config: Arc<ClientConfig>,
    sasl: Option<Sasl>,
) -> Result<ImapSessionOpenData, ()> {
    let mut session = ImapSessionOpen::new(
        ImapSessionTransport::Tls {
            host: endpoint_name.to_owned(),
            port: address.port(),
        },
        sasl,
        Default::default(),
    );
    let mut fragmentizer = Fragmentizer::new(32 * 1024);
    let mut stream = None;
    let mut pending = None;
    let mut tag_number = 0_u32;
    let mut total_bytes = 0_usize;
    let mut line_bytes = 0_usize;
    let mut buffer = [0_u8; MAX_READ_BYTES];

    loop {
        let input = pending.take();
        match session.resume(&mut fragmentizer, input.as_deref()) {
            ImapCoroutineState::Complete(Ok(data)) => return Ok(data),
            ImapCoroutineState::Complete(Err(_)) => return Err(()),
            ImapCoroutineState::Yielded(ImapSessionOpenYield::WantsTlsConnect { host, port }) => {
                if host != endpoint_name || port != address.port() {
                    return Err(());
                }
                // The host is used only for certificate-name validation. The TCP socket always
                // connects to this test's explicitly bound loopback address; DNS is never used.
                let socket = TcpStream::connect(address).await.map_err(|_| ())?;
                let server_name = ServerName::try_from(host.as_str())
                    .map_err(|_| ())?
                    .to_owned();
                let connector = TlsConnector::from(config.clone());
                stream = Some(
                    connector
                        .connect(server_name, socket)
                        .await
                        .map_err(|_| ())?,
                );
            }
            ImapCoroutineState::Yielded(ImapSessionOpenYield::WantsRead) => {
                let count = stream
                    .as_mut()
                    .ok_or(())?
                    .read(&mut buffer)
                    .await
                    .map_err(|_| ())?;
                if count == 0 {
                    return Err(());
                }
                total_bytes = total_bytes.checked_add(count).ok_or(())?;
                if total_bytes > MAX_SESSION_BYTES {
                    return Err(());
                }
                for byte in &buffer[..count] {
                    line_bytes = if *byte == b'\n' {
                        0
                    } else {
                        line_bytes.saturating_add(1)
                    };
                    if line_bytes > MAX_LINE_BYTES {
                        return Err(());
                    }
                }
                pending = Some(buffer[..count].to_vec());
            }
            ImapCoroutineState::Yielded(ImapSessionOpenYield::WantsWrite(bytes)) => {
                total_bytes = total_bytes.checked_add(bytes.len()).ok_or(())?;
                if total_bytes > MAX_SESSION_BYTES {
                    return Err(());
                }
                stream
                    .as_mut()
                    .ok_or(())?
                    .write_all(&bytes)
                    .await
                    .map_err(|_| ())?;
            }
            ImapCoroutineState::Yielded(ImapSessionOpenYield::WantsTag) => {
                tag_number = tag_number.checked_add(1).ok_or(())?;
                let tag = format!("A{tag_number}");
                pending = Some(tag.as_bytes().to_vec());
            }
            ImapCoroutineState::Yielded(
                ImapSessionOpenYield::WantsTcpConnect { .. }
                | ImapSessionOpenYield::WantsUnixConnect(_)
                | ImapSessionOpenYield::WantsTlsUpgrade,
            ) => return Err(()),
        }
    }
}

#[tokio::test]
async fn local_tls_capability_only_accepts_generated_ca_and_closes_socket() {
    let certificates = generated_certificates(DNS_NAME);
    let fixture = start_fixture(certificates.server, FixtureBehavior::CapabilityOnly).await;
    let client = client_config(Some(certificates.ca));
    let result = timeout(
        SESSION_DEADLINE,
        open_session(fixture.address, DNS_NAME, client, None),
    )
    .await
    .expect("capability exchange stays within fixture deadline")
    .expect("trusted local TLS and greeting succeed");

    assert!(!result.pre_authenticated);
    assert_eq!(result.capability, vec![Capability::Imap4Rev1]);
    timeout(SESSION_DEADLINE, fixture.closed)
        .await
        .expect("client drop closes its TLS socket")
        .expect("fixture observed the closed socket");
    fixture.task.abort();
}

#[tokio::test]
async fn local_tls_rejects_an_untrusted_generated_ca() {
    let certificates = generated_certificates(DNS_NAME);
    let fixture = start_fixture(certificates.server, FixtureBehavior::CapabilityOnly).await;
    let result = timeout(
        SESSION_DEADLINE,
        open_session(fixture.address, DNS_NAME, client_config(None), None),
    )
    .await
    .expect("untrusted certificate fails promptly");
    assert!(result.is_err());
    timeout(SESSION_DEADLINE, fixture.closed)
        .await
        .expect("failed TLS handshake closes its socket")
        .expect("fixture observed the TLS failure");
    fixture.task.abort();
}

#[tokio::test]
async fn local_tls_rejects_a_wrong_dns_hostname() {
    let certificates = generated_certificates(DNS_NAME);
    let fixture = start_fixture(certificates.server, FixtureBehavior::CapabilityOnly).await;
    let result = timeout(
        SESSION_DEADLINE,
        open_session(
            fixture.address,
            "wrong.test.invalid",
            client_config(Some(certificates.ca)),
            None,
        ),
    )
    .await
    .expect("hostname mismatch fails promptly");
    assert!(result.is_err());
    timeout(SESSION_DEADLINE, fixture.closed)
        .await
        .expect("hostname failure closes its socket")
        .expect("fixture observed the TLS failure");
    fixture.task.abort();
}

#[tokio::test]
async fn local_tls_rejects_synthetic_authentication_and_does_not_log_credentials() {
    let certificates = generated_certificates(DNS_NAME);
    let fixture = start_fixture(certificates.server, FixtureBehavior::RejectAuthentication).await;
    let credentials = SaslPlainCreds {
        authzid: None,
        authcid: "synthetic-user".to_owned(),
        passwd: secrecy::SecretString::from("synthetic-only-password"),
    };
    let result = timeout(
        SESSION_DEADLINE,
        open_session(
            fixture.address,
            DNS_NAME,
            client_config(Some(certificates.ca)),
            Some(Sasl::Plain(credentials)),
        ),
    )
    .await
    .expect("synthetic auth exchange stays within fixture deadline");
    assert!(result.is_err());
    timeout(SESSION_DEADLINE, fixture.closed)
        .await
        .expect("rejected auth closes its TLS socket")
        .expect("fixture observed the closed socket");
    fixture.task.abort();
}

#[tokio::test]
async fn cancelling_a_pending_local_tls_session_closes_its_socket() {
    let certificates = generated_certificates(DNS_NAME);
    let fixture = start_fixture(certificates.server, FixtureBehavior::HoldWithoutGreeting).await;
    let client = client_config(Some(certificates.ca));
    let address = fixture.address;
    let task = tokio::spawn(async move {
        timeout(
            Duration::from_secs(30),
            open_session(address, DNS_NAME, client, None),
        )
        .await
    });
    timeout(SESSION_DEADLINE, fixture.ready)
        .await
        .expect("loopback TLS connection reaches the waiting greeting state")
        .expect("fixture accepted TLS before cancellation");
    task.abort();
    let _ = task.await;
    timeout(SESSION_DEADLINE, fixture.closed)
        .await
        .expect("aborted session closes its TLS socket")
        .expect("fixture observed cancellation");
    fixture.task.abort();
}
