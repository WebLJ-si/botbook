//! Argon2id passwords and high-entropy, hash-only API tokens.
use argon2::{
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::{SaltString, rand_core::OsRng},
};
use botbook_core::{Error, Result, Secret, Uuid};
use sha2::{Digest, Sha256};

pub fn hash_password(password: &Secret) -> Result<Secret> {
    if !(12..=1024).contains(&password.expose().len()) {
        return Err(Error::InvalidInput);
    }
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.expose().as_bytes(), &salt)
        .map(|hash| Secret::new(hash.to_string()))
        .map_err(|_| Error::Storage)
}
pub fn verify_password(password: &Secret, hash: &Secret) -> Result<()> {
    if password.expose().len() > 1024 {
        return Err(Error::Unauthorized);
    }
    let hash = PasswordHash::new(hash.expose()).map_err(|_| Error::Unauthorized)?;
    Argon2::default()
        .verify_password(password.expose().as_bytes(), &hash)
        .map_err(|_| Error::Unauthorized)
}
pub fn digest(value: &[u8]) -> String {
    Sha256::digest(value)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
pub fn new_token() -> Secret {
    Secret::new(format!(
        "bb_{}{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn password_roundtrip_and_wrong_password() {
        let password = Secret::new("test password with length".into());
        let hash = hash_password(&password).unwrap();
        assert!(hash.expose().starts_with("$argon2id$"));
        assert!(verify_password(&password, &hash).is_ok());
        assert!(verify_password(&Secret::new("incorrect".into()), &hash).is_err());
        assert_ne!(hash.expose(), hash_password(&password).unwrap().expose());
    }
    #[test]
    fn tokens_are_unique_and_not_stored_as_plaintext() {
        let a = new_token();
        let b = new_token();
        assert_ne!(a.expose(), b.expose());
        assert_eq!(digest(a.expose().as_bytes()).len(), 64);
    }
}

pub mod crypto;
pub mod totp;
