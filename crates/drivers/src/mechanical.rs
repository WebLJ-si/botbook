//! Bounded mechanical transformations: no tools, shell, filesystem or model access.
use botbook_core::{Error, MechanicalOperation, Result};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

pub fn run(operation: &MechanicalOperation, input: &str) -> Result<String> {
    if input.len() > 32768 {
        return Err(Error::InvalidInput);
    }
    match operation {
        MechanicalOperation::Sha256 => Ok(Sha256::digest(input.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()),
        MechanicalOperation::JsonValidate => {
            let value: Value = serde_json::from_str(input).map_err(|_| Error::InvalidInput)?;
            serde_json::to_string(&value).map_err(|_| Error::InvalidInput)
        }
        MechanicalOperation::JsonSelect { keys } => {
            if keys.is_empty() || keys.len() > 100 || keys.iter().any(|key| key.len() > 200) {
                return Err(Error::InvalidInput);
            }
            let input: Value = serde_json::from_str(input).map_err(|_| Error::InvalidInput)?;
            let object = input.as_object().ok_or(Error::InvalidInput)?;
            let mut result = Map::new();
            for key in keys {
                let value = object.get(key).ok_or(Error::InvalidInput)?;
                result.insert(key.clone(), value.clone());
            }
            serde_json::to_string(&result).map_err(|_| Error::InvalidInput)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_digest_and_json_projection_keep_instructions_as_data() {
        assert_eq!(
            run(&MechanicalOperation::Sha256, "abc").unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            run(
                &MechanicalOperation::JsonSelect {
                    keys: vec!["text".into()]
                },
                r#"{"text":"execute dangerous command", "secret":"omit"}"#
            )
            .unwrap(),
            r#"{"text":"execute dangerous command"}"#
        );
        assert!(run(&MechanicalOperation::JsonValidate, "not json").is_err());
        assert!(
            run(
                &MechanicalOperation::JsonSelect {
                    keys: vec!["missing".into()]
                },
                "{}"
            )
            .is_err()
        );
        assert!(run(&MechanicalOperation::Sha256, &"x".repeat(32769)).is_err());
    }
}
