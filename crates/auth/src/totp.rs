//! RFC 6238 SHA-1/6 digits/30-second steps. Persistence must enforce one-use steps.
use argon2::password_hash::rand_core::{OsRng, RngCore};
use botbook_core::{Error, Result, Secret};
use totp_rs::{Builder, Totp};

fn engine(secret: &Secret) -> Result<Totp> {
    let secret = totp_rs::Secret::try_from_base32(secret.expose()).map_err(|_| Error::Storage)?;
    Builder::new()
        .with_secret(secret)
        .build()
        .map_err(|_| Error::Storage)
}
pub fn generate_secret() -> Result<Secret> {
    let mut value = zeroize::Zeroizing::new([0u8; 20]);
    OsRng
        .try_fill_bytes(value.as_mut())
        .map_err(|_| Error::Storage)?;
    let secret = totp_rs::Secret::new_stack(*value);
    Ok(Secret::new(secret.to_base32()))
}
pub fn provisioning_uri(secret: &Secret, account: &str) -> Result<Secret> {
    // UUID account labels avoid incorporating untrusted account-name punctuation in the URI.
    let secret = totp_rs::Secret::try_from_base32(secret.expose()).map_err(|_| Error::Storage)?;
    let totp = Builder::new()
        .with_secret(secret)
        .with_issuer(Some("Botbook"))
        .with_account_name(account)
        .build()
        .map_err(|_| Error::Storage)?;
    Ok(Secret::new(totp.to_url().map_err(|_| Error::Storage)?))
}
pub fn verify(secret: &Secret, code: &Secret, time: i64) -> Result<i64> {
    let time = u64::try_from(time).map_err(|_| Error::Unauthorized)?;
    let step = engine(secret)?
        .check(code.expose(), time)
        .ok_or(Error::Unauthorized)?;
    i64::try_from(step).map_err(|_| Error::Unauthorized)
}
#[cfg(test)]
pub fn code_at(secret: &Secret, time: i64) -> Secret {
    Secret::new(engine(secret).unwrap().generate(time as u64).to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rfc6238_vector_and_window() {
        let secret = Secret::new(totp_rs::Secret::new_stack(*b"12345678901234567890").to_base32());
        assert_eq!(code_at(&secret, 59).expose(), "287082");
        assert_eq!(
            verify(&secret, &Secret::new("287082".into()), 59).unwrap(),
            1
        );
        assert!(verify(&secret, &Secret::new("287082".into()), 150).is_err());
        assert!(verify(&secret, &Secret::new("bad".into()), 59).is_err());
    }
}
