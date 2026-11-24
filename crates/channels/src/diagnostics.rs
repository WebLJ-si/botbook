//! Owner-configured HTTPS transport for metadata-only diagnostic batches.
use botbook_core::{
    Error, Result, Secret, Uuid,
    diagnostics::{DiagnosticBatch, DiagnosticReceipt},
};
use reqwest::{Certificate, Client, Url};
use std::time::Duration;
pub struct DiagnosticCollector {
    client: Client,
    target: Url,
    credential: Secret,
    node: Uuid,
}
impl DiagnosticCollector {
    pub fn new(origin: &str, node: Uuid, credential: Secret, ca: Option<&[u8]>) -> Result<Self> {
        if !origin.starts_with("https://")
            || origin.len() > 2048
            || origin.contains(['@', '\\'])
            || origin
                .bytes()
                .any(|c| c.is_ascii_control() || c.is_ascii_whitespace())
        {
            return Err(Error::InvalidInput);
        }
        let mut target = Url::parse(origin).map_err(|_| Error::InvalidInput)?;
        if target.scheme() != "https"
            || target.host_str().is_none()
            || !target.username().is_empty()
            || target.password().is_some()
            || target.path() != "/"
            || target.query().is_some()
            || target.fragment().is_some()
            || target.port() == Some(0)
        {
            return Err(Error::InvalidInput);
        }
        if !(32..=256).contains(&credential.expose().len())
            || !credential.expose().bytes().all(|b| b.is_ascii_graphic())
        {
            return Err(Error::InvalidInput);
        }
        target.set_path("/v1/diagnostics/ingest");
        let mut builder = Client::builder()
            .https_only(true)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .no_gzip()
            .no_brotli()
            .no_zstd()
            .no_deflate()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10));
        if let Some(pem) = ca {
            if pem.is_empty() || pem.len() > 65536 {
                return Err(Error::InvalidInput);
            }
            let certs = Certificate::from_pem_bundle(pem).map_err(|_| Error::InvalidInput)?;
            if certs.is_empty() || certs.len() > 8 {
                return Err(Error::InvalidInput);
            }
            builder = builder.tls_certs_merge(certs);
        }
        Ok(Self {
            client: builder.build().map_err(|_| Error::ChannelUnavailable)?,
            target,
            credential,
            node,
        })
    }
    pub async fn send(&self, batch: &DiagnosticBatch) -> Result<DiagnosticReceipt> {
        let body = serde_json::to_vec(batch).map_err(|_| Error::InvalidInput)?;
        if body.len() > 40960 || batch.events.is_empty() || batch.events.len() > 50 {
            return Err(Error::InvalidInput);
        }
        let mut response = self
            .client
            .post(self.target.clone())
            .bearer_auth(self.credential.expose())
            .header("Content-Type", "application/json")
            .body(body)
            .send()
            .await
            .map_err(|_| Error::ChannelUnavailable)?;
        if !response.status().is_success() {
            return Err(Error::ChannelUnavailable);
        }
        if response.content_length().is_some_and(|n| n > 4096) {
            return Err(Error::ChannelUnavailable);
        }
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| Error::ChannelUnavailable)?
        {
            if body.len() + chunk.len() > 4096 {
                return Err(Error::ChannelUnavailable);
            }
            body.extend_from_slice(&chunk);
        }
        let receipt: DiagnosticReceipt =
            serde_json::from_slice(&body).map_err(|_| Error::ChannelUnavailable)?;
        if receipt.batch_id != batch.id
            || receipt.collector_node_id != self.node
            || receipt.accepted > batch.events.len()
        {
            return Err(Error::ChannelUnavailable);
        }
        Ok(receipt)
    }
}
