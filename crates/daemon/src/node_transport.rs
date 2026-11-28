//! Bounded node-to-node transfer over mutually authenticated TLS.
//!
//! This module is not wired into daemon startup. It only permits loopback
//! sockets until an operator-approved remote deployment policy exists.

use botbook_core::{
    Principal, Uuid,
    node_certificates::{ApprovedNodeCertificate, NodeCertificateState},
};
use botbook_store::remote_artifacts::MAX_REMOTE_ARTIFACT_BYTES;
use botbook_store::{OrgStore, certificate_der_matches_pin};
use sha2::{Digest, Sha256};
use std::{net::SocketAddr, sync::Arc, time::Duration};
use thiserror::Error;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};
use tokio_rustls::{
    TlsAcceptor, TlsConnector,
    rustls::{
        ClientConfig, RootCertStore, ServerConfig,
        pki_types::{CertificateDer, PrivateKeyDer, ServerName},
        server::WebPkiClientVerifier,
    },
};

pub const MAX_NODE_TRANSFER_BYTES: usize = 1024 * 1024;
const FRAME_MAGIC: &[u8; 4] = b"BBNT";
const FRAME_VERSION: u8 = 1;
const FRAME_HEADER_BYTES: usize = 4 + 1 + 4 + 32;
const ARTIFACT_MAGIC: &[u8; 4] = b"BBAR";
const ARTIFACT_VERSION: u8 = 1;
const ARTIFACT_HEADER_BYTES: usize = 4 + 1 + (16 * 6) + 32 + 8;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(10);
const PEER_CLOSE_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Debug, Error)]
pub enum NodeTransportError {
    #[error("node transport I/O failed")]
    Io(#[source] std::io::Error),
    #[error("node TLS configuration is invalid")]
    TlsConfiguration,
    #[error("node TLS authentication failed")]
    Authentication,
    #[error("approved node identity does not match the requested peer")]
    IdentityMismatch,
    #[error("node transfer frame is malformed or truncated")]
    InvalidFrame,
    #[error("node transfer exceeds the configured byte limit")]
    TransferTooLarge,
    #[error("node transfer SHA-256 digest did not match its payload")]
    ChecksumMismatch,
    #[error("node transport deadline elapsed")]
    Timeout,
    #[error("remote artifact authorization failed")]
    ArtifactAuthorization,
}

pub type NodeTransportResult<T> = std::result::Result<T, NodeTransportError>;

/// The organization and node identity expected from one authenticated peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeIdentity {
    pub organization_id: Uuid,
    pub node_id: Uuid,
}

/// TLS material for one node. Private key material is intentionally omitted
/// from Debug and is consumed into rustls configurations at construction.
pub struct NodeTls {
    acceptor: TlsAcceptor,
    connector: TlsConnector,
}

impl NodeTls {
    /// Builds client and server TLS configurations using the supplied CA roots.
    /// Both sides require a certificate from one of these roots; callers must
    /// still compare the negotiated peer's leaf certificate with its live pin.
    pub fn new(
        certificate_chain: Vec<CertificateDer<'static>>,
        private_key: PrivateKeyDer<'static>,
        trusted_roots: Vec<CertificateDer<'static>>,
    ) -> NodeTransportResult<Self> {
        if certificate_chain.is_empty() || trusted_roots.is_empty() {
            return Err(NodeTransportError::TlsConfiguration);
        }

        let mut root_store = RootCertStore::empty();
        for root in trusted_roots {
            root_store
                .add(root)
                .map_err(|_| NodeTransportError::TlsConfiguration)?;
        }
        let root_store = Arc::new(root_store);
        let provider = Arc::new(tokio_rustls::rustls::crypto::aws_lc_rs::default_provider());
        let client_config = ClientConfig::builder_with_provider(Arc::clone(&provider))
            .with_safe_default_protocol_versions()
            .map_err(|_| NodeTransportError::TlsConfiguration)?
            .with_root_certificates(Arc::clone(&root_store))
            .with_client_auth_cert(certificate_chain.clone(), private_key.clone_key())
            .map_err(|_| NodeTransportError::TlsConfiguration)?;

        let client_verifier = WebPkiClientVerifier::builder_with_provider(
            Arc::clone(&root_store),
            Arc::clone(&provider),
        )
        .build()
        .map_err(|_| NodeTransportError::TlsConfiguration)?;
        let server_config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|_| NodeTransportError::TlsConfiguration)?
            .with_client_cert_verifier(client_verifier)
            .with_single_cert(certificate_chain, private_key)
            .map_err(|_| NodeTransportError::TlsConfiguration)?;

        Ok(Self {
            acceptor: TlsAcceptor::from(Arc::new(server_config)),
            connector: TlsConnector::from(Arc::new(client_config)),
        })
    }

    /// Returns the server-side TLS acceptor for an explicitly managed listener.
    pub fn acceptor(&self) -> &TlsAcceptor {
        &self.acceptor
    }

    /// Returns the client-side TLS connector for an explicitly selected peer.
    pub fn connector(&self) -> &TlsConnector {
        &self.connector
    }
}

/// An established TLS peer whose leaf certificate has not yet been authorized
/// against the current organization-local node pin.
pub struct PendingPeer<S> {
    stream: S,
    peer_certificate_der: Vec<u8>,
}

impl<S> PendingPeer<S> {
    /// Reads the latest pin from the caller-selected organization store after
    /// the TLS handshake, then authorizes this peer against that pin.
    pub fn authorize_with_store(
        self,
        expected: NodeIdentity,
        organization: &mut OrgStore,
    ) -> NodeTransportResult<AuthorizedPeer<S>> {
        let current_pin = organization
            .node_certificate(expected.node_id)
            .map_err(|_| NodeTransportError::Authentication)?;
        self.authorize(expected, &current_pin)
    }

    fn authorize(
        self,
        expected: NodeIdentity,
        current_pin: &ApprovedNodeCertificate,
    ) -> NodeTransportResult<AuthorizedPeer<S>> {
        if current_pin.organization_id != expected.organization_id
            || current_pin.node_id != expected.node_id
        {
            return Err(NodeTransportError::IdentityMismatch);
        }
        if current_pin.state != NodeCertificateState::Approved {
            return Err(NodeTransportError::Authentication);
        }
        let matches = certificate_der_matches_pin(
            &self.peer_certificate_der,
            expected.organization_id,
            expected.node_id,
            current_pin,
        )
        .map_err(|_| NodeTransportError::Authentication)?;
        if !matches {
            return Err(NodeTransportError::Authentication);
        }
        Ok(AuthorizedPeer {
            stream: self.stream,
            peer: expected,
        })
    }
}

/// A TLS peer with both certificate-chain authentication and a current
/// organization/node fingerprint pin check.
pub struct AuthorizedPeer<S> {
    stream: S,
    peer: NodeIdentity,
}

impl<S> AuthorizedPeer<S> {
    pub fn peer(&self) -> NodeIdentity {
        self.peer
    }
}

impl<S> AuthorizedPeer<S>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    /// Sends one artifact only after the current task-scoped store grant permits
    /// the source task to read it. The receiver independently consumes its
    /// administrator-created destination grant.
    #[allow(clippy::too_many_arguments)]
    pub async fn send_remote_artifact(
        self,
        source_store: &mut OrgStore,
        actor: &Principal,
        local_source: NodeIdentity,
        source_task_id: Uuid,
        destination_task_id: Uuid,
        transfer_id: Uuid,
        sha256: &str,
    ) -> NodeTransportResult<[u8; 32]> {
        if local_source.organization_id != self.peer.organization_id
            || source_task_id.is_nil()
            || destination_task_id.is_nil()
            || transfer_id.is_nil()
            || local_source.node_id == self.peer.node_id
        {
            return Err(NodeTransportError::IdentityMismatch);
        }
        let source_pin = source_store
            .node_certificate(local_source.node_id)
            .map_err(|_| NodeTransportError::ArtifactAuthorization)?;
        if source_pin.state != NodeCertificateState::Approved
            || source_pin.organization_id != local_source.organization_id
            || source_pin.node_id != local_source.node_id
        {
            return Err(NodeTransportError::ArtifactAuthorization);
        }
        let bytes = source_store
            .read_artifact_for_task(actor, source_task_id, sha256)
            .map_err(|_| NodeTransportError::ArtifactAuthorization)?;
        if bytes.len() > MAX_REMOTE_ARTIFACT_BYTES {
            return Err(NodeTransportError::TransferTooLarge);
        }
        let hash = parse_digest(sha256)?;
        let actual_hash: [u8; 32] = Sha256::digest(&bytes).into();
        if actual_hash != hash {
            return Err(NodeTransportError::ChecksumMismatch);
        }
        let payload = encode_artifact_envelope(
            ArtifactEnvelopeMetadata {
                transfer_id,
                organization_id: self.peer.organization_id,
                source_node_id: local_source.node_id,
                destination_node_id: self.peer.node_id,
                source_task_id,
                destination_task_id,
                artifact_sha256: hash,
            },
            &bytes,
        )?;
        self.send_transfer(&payload).await
    }

    /// Receives one authenticated artifact envelope and stores it only when
    /// the organization-local destination grant is exact, current and unused.
    pub async fn receive_remote_artifact(
        self,
        destination_store: &mut OrgStore,
        local_destination: NodeIdentity,
    ) -> NodeTransportResult<botbook_store::remote_artifacts::RemoteArtifactReceipt> {
        if local_destination.organization_id != self.peer.organization_id
            || local_destination.node_id == self.peer.node_id
        {
            return Err(NodeTransportError::IdentityMismatch);
        }
        let destination_pin = destination_store
            .node_certificate(local_destination.node_id)
            .map_err(|_| NodeTransportError::ArtifactAuthorization)?;
        if destination_pin.state != NodeCertificateState::Approved
            || destination_pin.organization_id != local_destination.organization_id
            || destination_pin.node_id != local_destination.node_id
        {
            return Err(NodeTransportError::ArtifactAuthorization);
        }
        let authenticated_source = self.peer;
        let frame = self.receive_transfer().await?;
        let envelope = parse_artifact_envelope(&frame.bytes)?;
        validate_artifact_peer_binding(&envelope, authenticated_source, local_destination)?;
        destination_store
            .receive_remote_artifact_for_task(
                envelope.destination_task_id,
                envelope.transfer_id,
                envelope.source_node_id,
                envelope.destination_node_id,
                envelope.source_task_id,
                &hex_digest(&envelope.artifact_sha256),
                envelope.artifact_bytes,
            )
            .map_err(|_| NodeTransportError::ArtifactAuthorization)
    }
}

struct ArtifactEnvelope<'a> {
    transfer_id: Uuid,
    organization_id: Uuid,
    source_node_id: Uuid,
    destination_node_id: Uuid,
    source_task_id: Uuid,
    destination_task_id: Uuid,
    artifact_sha256: [u8; 32],
    artifact_bytes: &'a [u8],
}

#[derive(Clone, Copy)]
struct ArtifactEnvelopeMetadata {
    transfer_id: Uuid,
    organization_id: Uuid,
    source_node_id: Uuid,
    destination_node_id: Uuid,
    source_task_id: Uuid,
    destination_task_id: Uuid,
    artifact_sha256: [u8; 32],
}

fn validate_artifact_peer_binding(
    envelope: &ArtifactEnvelope<'_>,
    authenticated_source: NodeIdentity,
    local_destination: NodeIdentity,
) -> NodeTransportResult<()> {
    if authenticated_source.organization_id != local_destination.organization_id
        || envelope.organization_id != authenticated_source.organization_id
        || envelope.source_node_id != authenticated_source.node_id
        || envelope.destination_node_id != local_destination.node_id
    {
        return Err(NodeTransportError::IdentityMismatch);
    }
    Ok(())
}

fn encode_artifact_envelope(
    metadata: ArtifactEnvelopeMetadata,
    bytes: &[u8],
) -> NodeTransportResult<Vec<u8>> {
    if bytes.len() > MAX_REMOTE_ARTIFACT_BYTES
        || ARTIFACT_HEADER_BYTES + bytes.len() > MAX_NODE_TRANSFER_BYTES
    {
        return Err(NodeTransportError::TransferTooLarge);
    }
    let mut envelope = Vec::with_capacity(ARTIFACT_HEADER_BYTES + bytes.len());
    envelope.extend_from_slice(ARTIFACT_MAGIC);
    envelope.push(ARTIFACT_VERSION);
    for id in [
        metadata.transfer_id,
        metadata.organization_id,
        metadata.source_node_id,
        metadata.destination_node_id,
        metadata.source_task_id,
        metadata.destination_task_id,
    ] {
        envelope.extend_from_slice(id.as_bytes());
    }
    envelope.extend_from_slice(&metadata.artifact_sha256);
    envelope.extend_from_slice(
        &u64::try_from(bytes.len())
            .map_err(|_| NodeTransportError::TransferTooLarge)?
            .to_be_bytes(),
    );
    envelope.extend_from_slice(bytes);
    Ok(envelope)
}

fn parse_artifact_envelope(bytes: &[u8]) -> NodeTransportResult<ArtifactEnvelope<'_>> {
    if bytes.len() < ARTIFACT_HEADER_BYTES
        || &bytes[..4] != ARTIFACT_MAGIC
        || bytes[4] != ARTIFACT_VERSION
    {
        return Err(NodeTransportError::InvalidFrame);
    }
    fn read_uuid(bytes: &[u8], cursor: &mut usize) -> NodeTransportResult<Uuid> {
        let end = cursor
            .checked_add(16)
            .ok_or(NodeTransportError::InvalidFrame)?;
        let raw: [u8; 16] = bytes
            .get(*cursor..end)
            .ok_or(NodeTransportError::InvalidFrame)?
            .try_into()
            .map_err(|_| NodeTransportError::InvalidFrame)?;
        *cursor = end;
        Ok(Uuid::from_bytes(raw))
    }
    let mut cursor = 5;
    let transfer_id = read_uuid(bytes, &mut cursor)?;
    let organization_id = read_uuid(bytes, &mut cursor)?;
    let source_node_id = read_uuid(bytes, &mut cursor)?;
    let destination_node_id = read_uuid(bytes, &mut cursor)?;
    let source_task_id = read_uuid(bytes, &mut cursor)?;
    let destination_task_id = read_uuid(bytes, &mut cursor)?;
    let digest_end = cursor + 32;
    let artifact_sha256: [u8; 32] = bytes
        .get(cursor..digest_end)
        .ok_or(NodeTransportError::InvalidFrame)?
        .try_into()
        .map_err(|_| NodeTransportError::InvalidFrame)?;
    cursor = digest_end;
    let size_end = cursor + 8;
    let declared = u64::from_be_bytes(
        bytes
            .get(cursor..size_end)
            .ok_or(NodeTransportError::InvalidFrame)?
            .try_into()
            .map_err(|_| NodeTransportError::InvalidFrame)?,
    );
    if declared > MAX_REMOTE_ARTIFACT_BYTES as u64 {
        return Err(NodeTransportError::TransferTooLarge);
    }
    cursor = size_end;
    let artifact_bytes = bytes
        .get(cursor..)
        .ok_or(NodeTransportError::InvalidFrame)?;
    if artifact_bytes.len() as u64 != declared {
        return Err(NodeTransportError::InvalidFrame);
    }
    if transfer_id.is_nil()
        || organization_id.is_nil()
        || source_node_id.is_nil()
        || destination_node_id.is_nil()
        || source_task_id.is_nil()
        || destination_task_id.is_nil()
        || source_node_id == destination_node_id
    {
        return Err(NodeTransportError::InvalidFrame);
    }
    let actual: [u8; 32] = Sha256::digest(artifact_bytes).into();
    if actual != artifact_sha256 {
        return Err(NodeTransportError::ChecksumMismatch);
    }
    Ok(ArtifactEnvelope {
        transfer_id,
        organization_id,
        source_node_id,
        destination_node_id,
        source_task_id,
        destination_task_id,
        artifact_sha256,
        artifact_bytes,
    })
}

fn parse_digest(value: &str) -> NodeTransportResult<[u8; 32]> {
    if value.len() != 64 {
        return Err(NodeTransportError::ArtifactAuthorization);
    }
    let mut result = [0_u8; 32];
    for (index, output) in result.iter_mut().enumerate() {
        let start = index * 2;
        let pair = &value.as_bytes()[start..start + 2];
        let text =
            std::str::from_utf8(pair).map_err(|_| NodeTransportError::ArtifactAuthorization)?;
        *output =
            u8::from_str_radix(text, 16).map_err(|_| NodeTransportError::ArtifactAuthorization)?;
    }
    if hex_digest(&result) != value {
        return Err(NodeTransportError::ArtifactAuthorization);
    }
    Ok(result)
}

fn hex_digest(value: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut result = String::with_capacity(64);
    for byte in value {
        result.push(HEX[usize::from(byte >> 4)] as char);
        result.push(HEX[usize::from(byte & 0x0f)] as char);
    }
    result
}

impl<S> AuthorizedPeer<S>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    /// Sends one bounded frame and closes the TLS write side. The receiver
    /// independently verifies the SHA-256 digest before returning bytes. This
    /// consumes the peer so no second frame can reuse the connection.
    pub async fn send_transfer(mut self, payload: &[u8]) -> NodeTransportResult<[u8; 32]> {
        match timeout(
            TRANSFER_TIMEOUT,
            write_transfer_frame(&mut self.stream, payload),
        )
        .await
        {
            Ok(result) => result,
            Err(_) => {
                let _ = timeout(PEER_CLOSE_TIMEOUT, self.stream.shutdown()).await;
                Err(NodeTransportError::Timeout)
            }
        }
    }

    /// Receives exactly one bounded frame, rejects trailing bytes, and checks
    /// the advertised SHA-256 before exposing payload bytes to the caller.
    /// On timeout, it sends a bounded TLS close notification and consumes the
    /// peer so the connection cannot be reused.
    pub async fn receive_transfer(mut self) -> NodeTransportResult<NodeTransfer> {
        match timeout(TRANSFER_TIMEOUT, read_transfer_frame(&mut self.stream)).await {
            Ok(result) => result,
            Err(_) => {
                let _ = timeout(PEER_CLOSE_TIMEOUT, self.stream.shutdown()).await;
                Err(NodeTransportError::Timeout)
            }
        }
    }
}

#[derive(PartialEq, Eq)]
pub struct NodeTransfer {
    pub sha256: [u8; 32],
    pub bytes: Vec<u8>,
}

/// Completes one client-side TLS handshake to a loopback address. The server
/// name is used for standard certificate name verification and is not inferred
/// from an untrusted payload.
pub async fn connect_pending(
    address: SocketAddr,
    server_name: ServerName<'static>,
    connector: &TlsConnector,
) -> NodeTransportResult<PendingPeer<tokio_rustls::client::TlsStream<TcpStream>>> {
    require_loopback(address)?;
    let stream = timeout(CONNECT_TIMEOUT, TcpStream::connect(address))
        .await
        .map_err(|_| NodeTransportError::Timeout)?
        .map_err(NodeTransportError::Io)?;
    let stream = timeout(CONNECT_TIMEOUT, connector.connect(server_name, stream))
        .await
        .map_err(|_| NodeTransportError::Timeout)?
        .map_err(|_| NodeTransportError::Authentication)?;
    let peer_certificate_der = stream
        .get_ref()
        .1
        .peer_certificates()
        .and_then(|certificates| certificates.first())
        .map(|certificate| certificate.as_ref().to_vec())
        .ok_or(NodeTransportError::Authentication)?;
    Ok(PendingPeer {
        stream,
        peer_certificate_der,
    })
}

/// Accepts one loopback TCP peer and completes mandatory client-certificate
/// TLS authentication. This helper refuses listeners or clients on public IPs.
pub async fn accept_pending(
    listener: &TcpListener,
    acceptor: &TlsAcceptor,
) -> NodeTransportResult<PendingPeer<tokio_rustls::server::TlsStream<TcpStream>>> {
    let listening_address = listener.local_addr().map_err(NodeTransportError::Io)?;
    require_loopback(listening_address)?;
    let (stream, remote_address) = timeout(CONNECT_TIMEOUT, listener.accept())
        .await
        .map_err(|_| NodeTransportError::Timeout)?
        .map_err(NodeTransportError::Io)?;
    require_loopback(remote_address)?;
    let stream = timeout(CONNECT_TIMEOUT, acceptor.accept(stream))
        .await
        .map_err(|_| NodeTransportError::Timeout)?
        .map_err(|_| NodeTransportError::Authentication)?;
    let peer_certificate_der = stream
        .get_ref()
        .1
        .peer_certificates()
        .and_then(|certificates| certificates.first())
        .map(|certificate| certificate.as_ref().to_vec())
        .ok_or(NodeTransportError::Authentication)?;
    Ok(PendingPeer {
        stream,
        peer_certificate_der,
    })
}

fn require_loopback(address: SocketAddr) -> NodeTransportResult<()> {
    if !address.ip().is_loopback() {
        return Err(NodeTransportError::Authentication);
    }
    Ok(())
}

async fn write_transfer_frame<S>(stream: &mut S, payload: &[u8]) -> NodeTransportResult<[u8; 32]>
where
    S: AsyncWrite + Unpin,
{
    if payload.len() > MAX_NODE_TRANSFER_BYTES {
        return Err(NodeTransportError::TransferTooLarge);
    }
    let length = u32::try_from(payload.len()).map_err(|_| NodeTransportError::TransferTooLarge)?;
    let digest: [u8; 32] = Sha256::digest(payload).into();
    let mut header = [0; FRAME_HEADER_BYTES];
    header[..4].copy_from_slice(FRAME_MAGIC);
    header[4] = FRAME_VERSION;
    header[5..9].copy_from_slice(&length.to_be_bytes());
    header[9..].copy_from_slice(&digest);
    stream
        .write_all(&header)
        .await
        .map_err(map_frame_io_error)?;
    stream
        .write_all(payload)
        .await
        .map_err(map_frame_io_error)?;
    stream.shutdown().await.map_err(map_frame_io_error)?;
    Ok(digest)
}

async fn read_transfer_frame<S>(stream: &mut S) -> NodeTransportResult<NodeTransfer>
where
    S: AsyncRead + Unpin,
{
    let mut header = [0; FRAME_HEADER_BYTES];
    stream
        .read_exact(&mut header)
        .await
        .map_err(map_frame_io_error)?;
    if &header[..4] != FRAME_MAGIC || header[4] != FRAME_VERSION {
        return Err(NodeTransportError::InvalidFrame);
    }
    let length = u32::from_be_bytes(
        header[5..9]
            .try_into()
            .map_err(|_| NodeTransportError::InvalidFrame)?,
    ) as usize;
    if length > MAX_NODE_TRANSFER_BYTES {
        return Err(NodeTransportError::TransferTooLarge);
    }
    let mut expected_digest = [0; 32];
    expected_digest.copy_from_slice(&header[9..]);
    let mut bytes = vec![0; length];
    stream
        .read_exact(&mut bytes)
        .await
        .map_err(map_frame_io_error)?;
    let mut trailing = [0; 1];
    if stream
        .read(&mut trailing)
        .await
        .map_err(map_frame_io_error)?
        != 0
    {
        return Err(NodeTransportError::InvalidFrame);
    }
    let actual_digest: [u8; 32] = Sha256::digest(&bytes).into();
    if actual_digest != expected_digest {
        return Err(NodeTransportError::ChecksumMismatch);
    }
    Ok(NodeTransfer {
        sha256: actual_digest,
        bytes,
    })
}

fn map_frame_io_error(error: std::io::Error) -> NodeTransportError {
    if error.kind() == std::io::ErrorKind::UnexpectedEof {
        NodeTransportError::InvalidFrame
    } else {
        NodeTransportError::Io(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{Principal, Secret};
    use botbook_store::{OrgStore, Store};
    use rcgen::{
        BasicConstraints, Certificate, CertificateParams, ExtendedKeyUsagePurpose, IsCa, Issuer,
        KeyPair, KeyUsagePurpose,
    };
    use tempfile::TempDir;
    use tokio::{io::AsyncWriteExt, net::TcpListener};

    struct TestOrg {
        organization: OrgStore,
        owner: Principal,
        id: Uuid,
        _directory: TempDir,
    }

    fn test_org() -> TestOrg {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path()).unwrap();
        let (id, token) = store
            .bootstrap(
                "Loopback node transfer test",
                "owner",
                &Secret::new("test password".into()),
            )
            .unwrap();
        let organization = store.open(id).unwrap();
        let owner = organization.authenticate(&token).unwrap();
        TestOrg {
            organization,
            owner,
            id,
            _directory: directory,
        }
    }

    struct TestCertificate {
        certificate: Certificate,
        private_key_der: Vec<u8>,
    }

    fn test_ca() -> (Certificate, Issuer<'static, KeyPair>) {
        let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params.key_usages = vec![
            KeyUsagePurpose::KeyCertSign,
            KeyUsagePurpose::DigitalSignature,
        ];
        let key = KeyPair::generate().unwrap();
        let certificate = params.self_signed(&key).unwrap();
        (certificate, Issuer::new(params, key))
    }

    fn test_leaf(issuer: &Issuer<'_, KeyPair>, server_name: &str) -> TestCertificate {
        let mut params = CertificateParams::new(vec![server_name.to_owned()]).unwrap();
        params.key_usages.push(KeyUsagePurpose::DigitalSignature);
        params
            .extended_key_usages
            .push(ExtendedKeyUsagePurpose::ClientAuth);
        params
            .extended_key_usages
            .push(ExtendedKeyUsagePurpose::ServerAuth);
        let key = KeyPair::generate().unwrap();
        let certificate = params.signed_by(&key, issuer).unwrap();
        TestCertificate {
            certificate,
            private_key_der: key.serialize_der(),
        }
    }

    fn test_tls(ca: &Certificate, leaf: &TestCertificate) -> NodeTls {
        let certificate_der = CertificateDer::from(leaf.certificate.der().to_vec());
        let key_der = PrivateKeyDer::Pkcs8(
            tokio_rustls::rustls::pki_types::PrivatePkcs8KeyDer::from(leaf.private_key_der.clone()),
        );
        NodeTls::new(
            vec![certificate_der],
            key_der,
            vec![CertificateDer::from(ca.der().to_vec())],
        )
        .unwrap()
    }

    fn pin(org: Uuid, node: Uuid, certificate: &Certificate) -> ApprovedNodeCertificate {
        let digest: [u8; 32] = Sha256::digest(certificate.der().as_ref()).into();
        ApprovedNodeCertificate {
            organization_id: org,
            node_id: node,
            sha256_fingerprint: digest.iter().map(|byte| format!("{byte:02x}")).collect(),
            state: NodeCertificateState::Approved,
            revision: 1,
            updated_by: Uuid::new_v4(),
            updated_at: 0,
            revoked_by: None,
            revoked_at: None,
        }
    }

    fn identity(org: Uuid, node: Uuid) -> NodeIdentity {
        NodeIdentity {
            organization_id: org,
            node_id: node,
        }
    }

    fn frame_header(length: u32, digest: [u8; 32]) -> [u8; FRAME_HEADER_BYTES] {
        let mut header = [0; FRAME_HEADER_BYTES];
        header[..4].copy_from_slice(FRAME_MAGIC);
        header[4] = FRAME_VERSION;
        header[5..9].copy_from_slice(&length.to_be_bytes());
        header[9..].copy_from_slice(&digest);
        header
    }

    #[tokio::test]
    async fn node_transfer_uses_mutual_tls_and_checks_sha256_before_accepting_payload() {
        let mut organization = test_org();
        let org = organization.id;
        let node_a = Uuid::new_v4();
        let node_b = Uuid::new_v4();
        let (ca, issuer) = test_ca();
        let cert_a = test_leaf(&issuer, "localhost");
        let cert_b = test_leaf(&issuer, "localhost");
        let tls_a = test_tls(&ca, &cert_a);
        let tls_b = test_tls(&ca, &cert_b);
        let pin_a = pin(org, node_a, &cert_a.certificate);
        let pin_b = pin(org, node_b, &cert_b.certificate);
        organization
            .organization
            .enroll_node_certificate(&organization.owner, node_a, &pin_a.sha256_fingerprint)
            .unwrap();
        organization
            .organization
            .enroll_node_certificate(&organization.owner, node_b, &pin_b.sha256_fingerprint)
            .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server_name = ServerName::try_from("localhost".to_owned()).unwrap();
        let (server_pending, client_pending) = tokio::join!(
            accept_pending(&listener, &tls_b.acceptor),
            connect_pending(address, server_name, &tls_a.connector)
        );
        let authenticated_server = server_pending
            .unwrap()
            .authorize_with_store(identity(org, node_a), &mut organization.organization)
            .unwrap();
        let authenticated_client = client_pending
            .unwrap()
            .authorize_with_store(identity(org, node_b), &mut organization.organization)
            .unwrap();
        let payload = b"bounded node artifact payload";
        let sent_digest = authenticated_client.send_transfer(payload).await.unwrap();
        let received = authenticated_server.receive_transfer().await.unwrap();
        assert_eq!(received.bytes, payload);
        assert_eq!(received.sha256, sent_digest);
    }

    #[tokio::test]
    async fn node_transport_rejects_untrusted_ca() {
        let (ca_a, issuer_a) = test_ca();
        let (ca_b, issuer_b) = test_ca();
        let cert_a = test_leaf(&issuer_a, "localhost");
        let cert_b = test_leaf(&issuer_b, "localhost");
        let tls_a = test_tls(&ca_a, &cert_a);
        let tls_b = test_tls(&ca_b, &cert_b);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let acceptor = tls_b.acceptor;
        let server = tokio::spawn(async move { accept_pending(&listener, &acceptor).await });
        let server_name = ServerName::try_from("localhost".to_owned()).unwrap();
        let result = connect_pending(address, server_name, &tls_a.connector).await;
        assert!(matches!(result, Err(NodeTransportError::Authentication)));
        assert!(matches!(
            server.await.unwrap(),
            Err(NodeTransportError::Authentication)
        ));
    }

    #[tokio::test]
    async fn node_transport_rejects_server_name_mismatch() {
        let (ca, issuer) = test_ca();
        let cert_a = test_leaf(&issuer, "localhost");
        let cert_b = test_leaf(&issuer, "localhost");
        let tls_a = test_tls(&ca, &cert_a);
        let tls_b = test_tls(&ca, &cert_b);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let acceptor = tls_b.acceptor;
        let server = tokio::spawn(async move { accept_pending(&listener, &acceptor).await });
        let wrong_name = ServerName::try_from("wrong.example".to_owned()).unwrap();
        assert!(matches!(
            connect_pending(address, wrong_name, &tls_a.connector).await,
            Err(NodeTransportError::Authentication)
        ));
        assert!(matches!(
            server.await.unwrap(),
            Err(NodeTransportError::Authentication)
        ));
    }

    #[tokio::test]
    async fn node_transport_rejects_revoked_peer_pin() {
        let mut organization = test_org();
        let org = organization.id;
        let node_a = Uuid::new_v4();
        let node_b = Uuid::new_v4();
        let (ca, issuer) = test_ca();
        let cert_a = test_leaf(&issuer, "localhost");
        let cert_b = test_leaf(&issuer, "localhost");
        let tls_a = test_tls(&ca, &cert_a);
        let tls_b = test_tls(&ca, &cert_b);
        let pin_a = pin(org, node_a, &cert_a.certificate);
        let pin_b = pin(org, node_b, &cert_b.certificate);
        organization
            .organization
            .enroll_node_certificate(&organization.owner, node_a, &pin_a.sha256_fingerprint)
            .unwrap();
        organization
            .organization
            .enroll_node_certificate(&organization.owner, node_b, &pin_b.sha256_fingerprint)
            .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server_name = ServerName::try_from("localhost".to_owned()).unwrap();
        let (server_pending, client_pending) = tokio::join!(
            accept_pending(&listener, &tls_b.acceptor),
            connect_pending(address, server_name, &tls_a.connector)
        );
        organization
            .organization
            .revoke_node_certificate(&organization.owner, node_b, 1)
            .unwrap();
        assert!(matches!(
            client_pending
                .unwrap()
                .authorize_with_store(identity(org, node_b), &mut organization.organization),
            Err(NodeTransportError::Authentication)
        ));
        assert!(
            server_pending
                .unwrap()
                .authorize_with_store(identity(org, node_a), &mut organization.organization)
                .is_ok()
        );
    }

    #[tokio::test]
    async fn node_transport_rejects_a_trusted_but_unpinned_certificate() {
        let org = Uuid::new_v4();
        let node_a = Uuid::new_v4();
        let node_b = Uuid::new_v4();
        let (ca, issuer) = test_ca();
        let cert_a = test_leaf(&issuer, "localhost");
        let cert_b = test_leaf(&issuer, "localhost");
        let other_cert_b = test_leaf(&issuer, "localhost");
        let tls_a = test_tls(&ca, &cert_a);
        let tls_b = test_tls(&ca, &cert_b);
        let pin_a = pin(org, node_a, &cert_a.certificate);
        let wrong_pin_b = pin(org, node_b, &other_cert_b.certificate);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let acceptor = tls_b.acceptor;
        let expected_peer = identity(org, node_a);
        let server = tokio::spawn(async move {
            let pending = accept_pending(&listener, &acceptor).await.unwrap();
            pending.authorize(expected_peer, &pin_a).unwrap();
        });
        let server_name = ServerName::try_from("localhost".to_owned()).unwrap();
        let pending = connect_pending(address, server_name, &tls_a.connector)
            .await
            .unwrap();
        assert!(matches!(
            pending.authorize(identity(org, node_b), &wrong_pin_b),
            Err(NodeTransportError::Authentication)
        ));
        server.await.unwrap();
    }

    #[tokio::test]
    async fn node_transport_rejects_mismatched_peer_identity() {
        let org = Uuid::new_v4();
        let node = Uuid::new_v4();
        let other_node = Uuid::new_v4();
        let (ca, issuer) = test_ca();
        let certificate = test_leaf(&issuer, "localhost");
        let tls = test_tls(&ca, &certificate);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let acceptor = tls.acceptor;
        let pin = pin(org, node, &certificate.certificate);
        let server =
            tokio::spawn(async move { accept_pending(&listener, &acceptor).await.unwrap() });
        let server_name = ServerName::try_from("localhost".to_owned()).unwrap();
        let pending = connect_pending(address, server_name, &tls.connector)
            .await
            .unwrap();
        let pending_server = server.await.unwrap();
        assert!(matches!(
            pending.authorize(identity(org, other_node), &pin),
            Err(NodeTransportError::IdentityMismatch)
        ));
        drop(pending_server);
    }

    #[tokio::test]
    async fn node_transfer_rejects_oversize_before_payload_allocation() {
        let (mut sender, mut receiver) = tokio::io::duplex(64);
        let header = frame_header((MAX_NODE_TRANSFER_BYTES + 1) as u32, [0; 32]);
        sender.write_all(&header).await.unwrap();
        assert!(matches!(
            read_transfer_frame(&mut receiver).await,
            Err(NodeTransportError::TransferTooLarge)
        ));

        let (mut sender, mut receiver) = tokio::io::duplex(64);
        let payload = vec![0; MAX_NODE_TRANSFER_BYTES + 1];
        assert!(matches!(
            write_transfer_frame(&mut sender, &payload).await,
            Err(NodeTransportError::TransferTooLarge)
        ));
        drop(sender);
        let mut received = [0; 1];
        assert_eq!(receiver.read(&mut received).await.unwrap(), 0);
    }

    #[test]
    fn node_transport_rejects_non_loopback_addresses() {
        assert!(require_loopback("127.0.0.1:0".parse().unwrap()).is_ok());
        assert!(matches!(
            require_loopback("192.0.2.1:443".parse().unwrap()),
            Err(NodeTransportError::Authentication)
        ));
        assert!(matches!(
            require_loopback("[2001:db8::1]:443".parse().unwrap()),
            Err(NodeTransportError::Authentication)
        ));
    }

    #[tokio::test]
    async fn node_transfer_rejects_truncated_payload_and_checksum_mismatch() {
        let (mut sender, mut receiver) = tokio::io::duplex(64);
        let payload = b"complete";
        let correct_digest: [u8; 32] = Sha256::digest(payload).into();
        let header = frame_header(payload.len() as u32, correct_digest);
        sender.write_all(&header).await.unwrap();
        sender.write_all(&payload[..3]).await.unwrap();
        sender.shutdown().await.unwrap();
        assert!(matches!(
            read_transfer_frame(&mut receiver).await,
            Err(NodeTransportError::InvalidFrame)
        ));

        let (mut sender, mut receiver) = tokio::io::duplex(64);
        let header = frame_header(payload.len() as u32, [0; 32]);
        sender.write_all(&header).await.unwrap();
        sender.write_all(payload).await.unwrap();
        sender.shutdown().await.unwrap();
        assert!(matches!(
            read_transfer_frame(&mut receiver).await,
            Err(NodeTransportError::ChecksumMismatch)
        ));
    }

    #[tokio::test]
    async fn node_transfer_rejects_trailing_bytes_without_exposing_payload() {
        let (mut sender, mut receiver) = tokio::io::duplex(128);
        let payload = b"valid frame payload";
        let digest: [u8; 32] = Sha256::digest(payload).into();
        sender
            .write_all(&frame_header(payload.len() as u32, digest))
            .await
            .unwrap();
        sender.write_all(payload).await.unwrap();
        sender.write_all(b"extra").await.unwrap();
        sender.shutdown().await.unwrap();
        assert!(matches!(
            read_transfer_frame(&mut receiver).await,
            Err(NodeTransportError::InvalidFrame)
        ));
    }

    #[tokio::test]
    async fn configured_transfer_timeout_closes_a_stalled_tls_peer() {
        let mut organization = test_org();
        let org = organization.id;
        let node_a = Uuid::new_v4();
        let node_b = Uuid::new_v4();
        let (ca, issuer) = test_ca();
        let cert_a = test_leaf(&issuer, "localhost");
        let cert_b = test_leaf(&issuer, "localhost");
        let tls_a = test_tls(&ca, &cert_a);
        let tls_b = test_tls(&ca, &cert_b);
        let pin_a = pin(org, node_a, &cert_a.certificate);
        let pin_b = pin(org, node_b, &cert_b.certificate);
        organization
            .organization
            .enroll_node_certificate(&organization.owner, node_a, &pin_a.sha256_fingerprint)
            .unwrap();
        organization
            .organization
            .enroll_node_certificate(&organization.owner, node_b, &pin_b.sha256_fingerprint)
            .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server_name = ServerName::try_from("localhost".to_owned()).unwrap();
        let (server_pending, client_pending) = tokio::join!(
            accept_pending(&listener, &tls_b.acceptor),
            connect_pending(address, server_name, &tls_a.connector)
        );
        let remote = server_pending
            .unwrap()
            .authorize_with_store(identity(org, node_a), &mut organization.organization)
            .unwrap();
        let stalled_receiver = client_pending
            .unwrap()
            .authorize_with_store(identity(org, node_b), &mut organization.organization)
            .unwrap();
        let remote_peer_closed = tokio::spawn(async move {
            let mut remote = remote;
            let mut byte = [0; 1];
            remote.stream.read(&mut byte).await.unwrap()
        });

        assert!(matches!(
            stalled_receiver.receive_transfer().await,
            Err(NodeTransportError::Timeout)
        ));
        assert_eq!(remote_peer_closed.await.unwrap(), 0);
    }

    #[test]
    fn remote_artifact_envelope_binds_identity_size_and_digest() {
        let bytes = b"small artifact";
        let hash: [u8; 32] = Sha256::digest(bytes).into();
        let transfer_id = Uuid::new_v4();
        let organization_id = Uuid::new_v4();
        let source_node_id = Uuid::new_v4();
        let destination_node_id = Uuid::new_v4();
        let source_task_id = Uuid::new_v4();
        let destination_task_id = Uuid::new_v4();
        let payload = encode_artifact_envelope(
            ArtifactEnvelopeMetadata {
                transfer_id,
                organization_id,
                source_node_id,
                destination_node_id,
                source_task_id,
                destination_task_id,
                artifact_sha256: hash,
            },
            bytes,
        )
        .unwrap();
        let parsed = parse_artifact_envelope(&payload).unwrap();
        assert_eq!(parsed.transfer_id, transfer_id);
        assert_eq!(parsed.organization_id, organization_id);
        assert_eq!(parsed.source_node_id, source_node_id);
        assert_eq!(parsed.destination_node_id, destination_node_id);
        assert_eq!(parsed.source_task_id, source_task_id);
        assert_eq!(parsed.destination_task_id, destination_task_id);
        assert_eq!(parsed.artifact_sha256, hash);
        assert_eq!(parsed.artifact_bytes, bytes);
    }

    #[test]
    fn remote_artifact_envelope_rejects_declared_size_and_digest_mismatch() {
        let bytes = b"bounded";
        let hash: [u8; 32] = Sha256::digest(bytes).into();
        let mut payload = encode_artifact_envelope(
            ArtifactEnvelopeMetadata {
                transfer_id: Uuid::new_v4(),
                organization_id: Uuid::new_v4(),
                source_node_id: Uuid::new_v4(),
                destination_node_id: Uuid::new_v4(),
                source_task_id: Uuid::new_v4(),
                destination_task_id: Uuid::new_v4(),
                artifact_sha256: hash,
            },
            bytes,
        )
        .unwrap();
        let size_offset = ARTIFACT_HEADER_BYTES - 8;
        payload[size_offset + 7] = payload[size_offset + 7].wrapping_add(1);
        assert!(matches!(
            parse_artifact_envelope(&payload),
            Err(NodeTransportError::InvalidFrame)
        ));
        payload[size_offset..ARTIFACT_HEADER_BYTES].copy_from_slice(&(u64::MAX).to_be_bytes());
        assert!(matches!(
            parse_artifact_envelope(&payload),
            Err(NodeTransportError::TransferTooLarge)
        ));
        payload[size_offset..ARTIFACT_HEADER_BYTES]
            .copy_from_slice(&(bytes.len() as u64).to_be_bytes());
        let last = payload.len() - 1;
        payload[last] ^= 1;
        assert!(matches!(
            parse_artifact_envelope(&payload),
            Err(NodeTransportError::ChecksumMismatch)
        ));
    }

    #[test]
    fn remote_artifact_envelope_rejects_cross_org_and_mismatched_node_binding() {
        let bytes = b"same org only";
        let hash: [u8; 32] = Sha256::digest(bytes).into();
        let organization_id = Uuid::new_v4();
        let source_node_id = Uuid::new_v4();
        let destination_node_id = Uuid::new_v4();
        let payload = encode_artifact_envelope(
            ArtifactEnvelopeMetadata {
                transfer_id: Uuid::new_v4(),
                organization_id,
                source_node_id,
                destination_node_id,
                source_task_id: Uuid::new_v4(),
                destination_task_id: Uuid::new_v4(),
                artifact_sha256: hash,
            },
            bytes,
        )
        .unwrap();
        let envelope = parse_artifact_envelope(&payload).unwrap();
        assert!(
            validate_artifact_peer_binding(
                &envelope,
                identity(organization_id, source_node_id),
                identity(organization_id, destination_node_id),
            )
            .is_ok()
        );
        assert!(matches!(
            validate_artifact_peer_binding(
                &envelope,
                identity(Uuid::new_v4(), source_node_id),
                identity(organization_id, destination_node_id),
            ),
            Err(NodeTransportError::IdentityMismatch)
        ));
        assert!(matches!(
            validate_artifact_peer_binding(
                &envelope,
                identity(organization_id, Uuid::new_v4()),
                identity(organization_id, destination_node_id),
            ),
            Err(NodeTransportError::IdentityMismatch)
        ));
    }
}
