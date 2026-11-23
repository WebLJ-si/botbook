//! AEAD for retrievable application secrets, with authenticated identity/purpose binding.
use argon2::password_hash::rand_core::{OsRng, RngCore};
use botbook_core::{Error, Result, Secret};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use zeroize::Zeroizing;

#[derive(Debug)]
pub struct VaultKey(Zeroizing<[u8; 32]>);
impl VaultKey {
    pub fn generate() -> Result<Self> {
        let mut bytes = Zeroizing::new([0u8; 32]);
        OsRng
            .try_fill_bytes(bytes.as_mut())
            .map_err(|_| Error::Storage)?;
        Ok(Self(bytes))
    }
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Ok(Self(Zeroizing::new(
            bytes.try_into().map_err(|_| Error::Storage)?,
        )))
    }
    /// For persistence in the private DATA_DIR key file only. Never include in a log/response.
    pub fn expose_bytes(&self) -> &[u8] {
        self.0.as_ref()
    }
    pub fn seal(&self, value: &Secret, identity: &[u8]) -> Result<Vec<u8>> {
        let cipher =
            XChaCha20Poly1305::new_from_slice(self.expose_bytes()).map_err(|_| Error::Storage)?;
        let mut nonce = [0u8; 24];
        OsRng
            .try_fill_bytes(&mut nonce)
            .map_err(|_| Error::Storage)?;
        let mut envelope = Vec::with_capacity(1 + 24 + value.expose().len() + 16);
        envelope.push(1);
        envelope.extend_from_slice(&nonce);
        let ciphertext = cipher
            .encrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: value.expose().as_bytes(),
                    aad: identity,
                },
            )
            .map_err(|_| Error::Storage)?;
        envelope.extend_from_slice(&ciphertext);
        Ok(envelope)
    }
    pub fn open(&self, envelope: &[u8], identity: &[u8]) -> Result<Secret> {
        if envelope.len() < 41 || envelope[0] != 1 {
            return Err(Error::Storage);
        }
        let cipher =
            XChaCha20Poly1305::new_from_slice(self.expose_bytes()).map_err(|_| Error::Storage)?;
        let bytes = Zeroizing::new(
            cipher
                .decrypt(
                    XNonce::from_slice(&envelope[1..25]),
                    Payload {
                        msg: &envelope[25..],
                        aad: identity,
                    },
                )
                .map_err(|_| Error::Storage)?,
        );
        let value = std::str::from_utf8(bytes.as_slice()).map_err(|_| Error::Storage)?;
        Ok(Secret::new(value.to_owned()))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ciphertext_is_randomized_and_identity_bound() {
        let key = VaultKey::generate().unwrap();
        let secret = Secret::new("sensitive value".into());
        let one = key.seal(&secret, b"identity-a").unwrap();
        let two = key.seal(&secret, b"identity-a").unwrap();
        assert_ne!(one, two);
        assert_eq!(
            key.open(&one, b"identity-a").unwrap().expose(),
            secret.expose()
        );
        assert!(key.open(&one, b"identity-b").is_err());
        assert!(
            VaultKey::generate()
                .unwrap()
                .open(&one, b"identity-a")
                .is_err()
        );
        let mut tampered = one;
        tampered[30] ^= 1;
        assert!(key.open(&tampered, b"identity-a").is_err());
    }
}
