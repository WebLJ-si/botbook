//! Admin-managed organization-local node certificate fingerprint pins.
use super::{OrgStore, audit, now, storage, uuid, validate_actor};
use botbook_core::{
    Error, Principal, Result, Uuid,
    node_certificates::{ApprovedNodeCertificate, NodeCertificateState},
};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

const MAX_CERTIFICATE_DER_BYTES: usize = 64 * 1024;
type CertificateRow = (
    String,
    String,
    i64,
    String,
    i64,
    Option<String>,
    Option<i64>,
);

pub fn validate_sha256_fingerprint(value: &str) -> Result<&str> {
    if value.len() != 64
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(Error::InvalidInput);
    }
    Ok(value)
}

/// Checks only bounded, canonical outer DER SEQUENCE framing. This is not an X.509 parser.
fn validate_der_sequence(der: &[u8]) -> Result<()> {
    if der.len() < 2 || der.len() > MAX_CERTIFICATE_DER_BYTES || der[0] != 0x30 {
        return Err(Error::InvalidInput);
    }
    let first_length = der[1];
    let (header_len, content_len) = if first_length < 0x80 {
        (2, usize::from(first_length))
    } else {
        let length_octets = usize::from(first_length & 0x7f);
        if length_octets == 0
            || length_octets > std::mem::size_of::<usize>()
            || der.len() < 2 + length_octets
            || der[2] == 0
        {
            return Err(Error::InvalidInput);
        }
        let mut content_len = 0_usize;
        for octet in &der[2..2 + length_octets] {
            content_len = content_len
                .checked_mul(256)
                .and_then(|value| value.checked_add(usize::from(*octet)))
                .ok_or(Error::InvalidInput)?;
        }
        let minimum = 1_usize
            .checked_shl(((length_octets - 1) * 8) as u32)
            .ok_or(Error::InvalidInput)?;
        if content_len < 128 || content_len < minimum {
            return Err(Error::InvalidInput);
        }
        (2 + length_octets, content_len)
    };
    if content_len == 0
        || header_len
            .checked_add(content_len)
            .is_none_or(|encoded_len| encoded_len != der.len())
    {
        return Err(Error::InvalidInput);
    }
    Ok(())
}

/// Compares supplied certificate DER with a previously loaded organization/node pin.
/// The caller must load `pin` from the intended tenant database. This hashes bytes
/// only; it performs no TLS handshake and accepts no claim of peer identity.
pub fn certificate_der_matches_pin(
    der: &[u8],
    expected_organization_id: Uuid,
    expected_node_id: Uuid,
    pin: &ApprovedNodeCertificate,
) -> Result<bool> {
    validate_der_sequence(der)?;
    if pin.organization_id != expected_organization_id || pin.node_id != expected_node_id {
        return Err(Error::Forbidden);
    }
    let expected = validate_sha256_fingerprint(&pin.sha256_fingerprint)?;
    if pin.state != NodeCertificateState::Approved {
        return Ok(false);
    }
    Ok(botbook_auth::digest(der).as_bytes() == expected.as_bytes())
}

fn admin_tx<'a>(conn: &'a mut rusqlite::Connection, actor: &Principal) -> Result<Transaction<'a>> {
    actor.admin()?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(storage)?;
    validate_actor(&tx, actor)?;
    Ok(tx)
}

fn org_id(tx: &Transaction<'_>) -> Result<Uuid> {
    let id: String = tx
        .query_row("SELECT id FROM organization LIMIT 1", [], |row| row.get(0))
        .map_err(storage)?;
    uuid(id)
}

fn read(tx: &Transaction<'_>, node_id: Uuid) -> Result<ApprovedNodeCertificate> {
    let row: Option<CertificateRow> = tx
        .query_row(
            "SELECT sha256_fingerprint,state,revision,updated_by,updated_at,revoked_by,revoked_at FROM approved_node_certificates WHERE node_id=?1",
            [node_id.to_string()],
            |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?,row.get(5)?,row.get(6)?)),
        )
        .optional()
        .map_err(storage)?;
    let (sha256_fingerprint, state, revision, updated_by, updated_at, revoked_by, revoked_at) =
        row.ok_or(Error::NotFound)?;
    let state = match state.as_str() {
        "approved" => NodeCertificateState::Approved,
        "revoked" => NodeCertificateState::Revoked,
        _ => return Err(Error::Storage),
    };
    Ok(ApprovedNodeCertificate {
        organization_id: org_id(tx)?,
        node_id,
        sha256_fingerprint,
        state,
        revision,
        updated_by: uuid(updated_by)?,
        updated_at,
        revoked_by: revoked_by.map(uuid).transpose()?,
        revoked_at,
    })
}

impl OrgStore {
    /// Reads the current organization-scoped node certificate pin.
    pub fn node_certificate(&mut self, node_id: Uuid) -> Result<ApprovedNodeCertificate> {
        if node_id.is_nil() {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Deferred)
            .map_err(storage)?;
        let value = read(&tx, node_id)?;
        tx.commit().map_err(storage)?;
        Ok(value)
    }

    /// Enrolls a fixed-format fingerprint pin; this is not a TLS identity check.
    pub fn enroll_node_certificate(
        &mut self,
        actor: &Principal,
        node_id: Uuid,
        fingerprint: &str,
    ) -> Result<ApprovedNodeCertificate> {
        validate_sha256_fingerprint(fingerprint)?;
        if node_id.is_nil() {
            return Err(Error::InvalidInput);
        }
        let tx = admin_tx(&mut self.conn, actor)?;
        let at = now()?;
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM approved_node_certificates WHERE node_id=?1)",
                [node_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if exists {
            return Err(Error::Conflict);
        }
        tx.execute(
            "INSERT INTO approved_node_certificates(node_id,sha256_fingerprint,state,revision,updated_by,updated_at) VALUES(?1,?2,'approved',1,?3,?4)",
            params![node_id.to_string(),fingerprint,actor.user_id.to_string(),at],
        )
        .map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "node_certificate.enrolled",
            &node_id.to_string(),
        )?;
        let value = read(&tx, node_id)?;
        tx.commit().map_err(storage)?;
        Ok(value)
    }

    /// Replaces an active pin only at the caller's current revision.
    pub fn rotate_node_certificate(
        &mut self,
        actor: &Principal,
        node_id: Uuid,
        fingerprint: &str,
        expected_revision: i64,
    ) -> Result<ApprovedNodeCertificate> {
        validate_sha256_fingerprint(fingerprint)?;
        if expected_revision <= 0 {
            return Err(Error::InvalidInput);
        }
        let tx = admin_tx(&mut self.conn, actor)?;
        let at = now()?;
        if tx.execute(
            "UPDATE approved_node_certificates SET sha256_fingerprint=?1,revision=revision+1,updated_by=?2,updated_at=?3 WHERE node_id=?4 AND state='approved' AND revision=?5",
            params![fingerprint,actor.user_id.to_string(),at,node_id.to_string(),expected_revision],
        ).map_err(storage)? != 1 {
            let exists: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM approved_node_certificates WHERE node_id=?1)",[node_id.to_string()],|row|row.get(0)).map_err(storage)?;
            return Err(if exists { Error::Conflict } else { Error::NotFound });
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "node_certificate.rotated",
            &node_id.to_string(),
        )?;
        let value = read(&tx, node_id)?;
        tx.commit().map_err(storage)?;
        Ok(value)
    }

    /// Revokes a pin fail-closed; revoked node IDs cannot be re-enrolled.
    pub fn revoke_node_certificate(
        &mut self,
        actor: &Principal,
        node_id: Uuid,
        expected_revision: i64,
    ) -> Result<ApprovedNodeCertificate> {
        if expected_revision <= 0 {
            return Err(Error::InvalidInput);
        }
        let tx = admin_tx(&mut self.conn, actor)?;
        let at = now()?;
        if tx.execute(
            "UPDATE approved_node_certificates SET state='revoked',revision=revision+1,updated_by=?1,updated_at=?2,revoked_by=?1,revoked_at=?2 WHERE node_id=?3 AND state='approved' AND revision=?4",
            params![actor.user_id.to_string(),at,node_id.to_string(),expected_revision],
        ).map_err(storage)? != 1 {
            let exists: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM approved_node_certificates WHERE node_id=?1)",[node_id.to_string()],|row|row.get(0)).map_err(storage)?;
            return Err(if exists { Error::Conflict } else { Error::NotFound });
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "node_certificate.revoked",
            &node_id.to_string(),
        )?;
        let value = read(&tx, node_id)?;
        tx.commit().map_err(storage)?;
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{Role, Scope, Secret};

    const FP_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const FP_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    #[test]
    fn enrollment_rotation_and_revocation_are_admin_only_revisioned_and_audited() {
        let (_temp, store, org_id, owner_token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let owner = org.authenticate(&owner_token).unwrap();
        let node = Uuid::new_v4();
        let enrolled = org.enroll_node_certificate(&owner, node, FP_A).unwrap();
        assert_eq!(enrolled.revision, 1);
        assert_eq!(enrolled.organization_id, org_id);
        assert_eq!(enrolled.sha256_fingerprint, FP_A);
        assert!(matches!(
            org.rotate_node_certificate(&owner, node, FP_B, 0),
            Err(Error::InvalidInput)
        ));
        assert_eq!(
            org.rotate_node_certificate(&owner, node, FP_B, 1)
                .unwrap()
                .revision,
            2
        );
        assert!(matches!(
            org.rotate_node_certificate(&owner, node, FP_A, 1),
            Err(Error::Conflict)
        ));
        let revoked = org.revoke_node_certificate(&owner, node, 2).unwrap();
        assert_eq!(revoked.state, NodeCertificateState::Revoked);
        assert_eq!(revoked.revision, 3);
        assert!(matches!(
            org.rotate_node_certificate(&owner, node, FP_A, 3),
            Err(Error::Conflict)
        ));
        assert!(matches!(
            org.enroll_node_certificate(&owner, node, FP_A),
            Err(Error::Conflict)
        ));
        assert!(org.verify_audit().unwrap() >= 3);
        let audit_records: Vec<(String, String)> = {
            let mut statement = org
                .conn
                .prepare(
                    "SELECT action,target FROM audit WHERE action LIKE 'node_certificate.%' ORDER BY seq",
                )
                .unwrap();
            statement
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .unwrap()
                .collect::<std::result::Result<_, _>>()
                .unwrap()
        };
        assert_eq!(
            audit_records,
            vec![
                ("node_certificate.enrolled".into(), node.to_string()),
                ("node_certificate.rotated".into(), node.to_string()),
                ("node_certificate.revoked".into(), node.to_string()),
            ]
        );
    }

    #[test]
    fn node_certificate_lookup_returns_the_current_organization_scoped_pin() {
        let (_temp, store, org_id, owner_token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let owner = org.authenticate(&owner_token).unwrap();
        let node = Uuid::new_v4();
        let enrolled = org.enroll_node_certificate(&owner, node, FP_A).unwrap();
        assert_eq!(org.node_certificate(node).unwrap(), enrolled);
        let rotated = org.rotate_node_certificate(&owner, node, FP_B, 1).unwrap();
        assert_eq!(org.node_certificate(node).unwrap(), rotated);
        let revoked = org.revoke_node_certificate(&owner, node, 2).unwrap();
        assert_eq!(org.node_certificate(node).unwrap(), revoked);
        assert!(matches!(
            org.node_certificate(Uuid::new_v4()),
            Err(Error::NotFound)
        ));
        assert!(matches!(
            org.node_certificate(Uuid::nil()),
            Err(Error::InvalidInput)
        ));
    }

    #[test]
    fn pin_rotation_revocation_fails_closed_for_stale_revision_and_scope() {
        let (_temp, store, org_id, owner_token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let owner = org.authenticate(&owner_token).unwrap();
        let node_id = Uuid::new_v4();
        let der_a = [0x30, 0x03, 0x02, 0x01, 0x00];
        let der_b = [0x30, 0x03, 0x02, 0x01, 0x01];
        let fp_a = "b560833d6f787af46113b96aad4dd5b5d1ae00dccc69cf30cc92bed651c56617";
        let fp_b = "1b65f68a522c858715f5dd951cd0402dc16691778814bf0759822b7a257421d0";

        let enrolled = org.enroll_node_certificate(&owner, node_id, fp_a).unwrap();
        assert!(certificate_der_matches_pin(&der_a, org_id, node_id, &enrolled).unwrap());
        let rotated = org
            .rotate_node_certificate(&owner, node_id, fp_b, enrolled.revision)
            .unwrap();
        assert_eq!(rotated.revision, enrolled.revision + 1);
        assert!(!certificate_der_matches_pin(&der_a, org_id, node_id, &rotated).unwrap());
        assert!(certificate_der_matches_pin(&der_b, org_id, node_id, &rotated).unwrap());
        assert!(matches!(
            certificate_der_matches_pin(&der_b, Uuid::new_v4(), node_id, &rotated),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            certificate_der_matches_pin(&der_b, org_id, Uuid::new_v4(), &rotated),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            org.rotate_node_certificate(&owner, node_id, fp_a, enrolled.revision),
            Err(Error::Conflict)
        ));
        assert!(certificate_der_matches_pin(&der_b, org_id, node_id, &rotated).unwrap());

        let revoked = org
            .revoke_node_certificate(&owner, node_id, rotated.revision)
            .unwrap();
        assert_eq!(revoked.revision, rotated.revision + 1);
        assert!(!certificate_der_matches_pin(&der_b, org_id, node_id, &revoked).unwrap());
        assert!(matches!(
            org.rotate_node_certificate(&owner, node_id, fp_b, rotated.revision),
            Err(Error::Conflict)
        ));
        assert!(org.verify_audit().is_ok());
    }

    #[test]
    fn fingerprint_format_and_current_admin_are_revalidated() {
        let (_temp, store, org_id, owner_token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let owner = org.authenticate(&owner_token).unwrap();
        let token = org
            .create_user(
                &owner,
                "node-writer",
                &Secret::new("synthetic fixture password".into()),
                Role::Member,
                Scope::Write,
            )
            .unwrap();
        let writer = org.authenticate(&token).unwrap();
        let node = Uuid::new_v4();
        assert!(matches!(
            org.enroll_node_certificate(&writer, node, FP_A),
            Err(Error::Forbidden)
        ));
        let uppercase = "A".repeat(64);
        let non_hex = "g".repeat(64);
        let short = "a".repeat(63);
        for malformed in ["", uppercase.as_str(), non_hex.as_str(), short.as_str()] {
            assert!(matches!(
                validate_sha256_fingerprint(malformed),
                Err(Error::InvalidInput)
            ));
        }
        assert_eq!(validate_sha256_fingerprint(FP_A).unwrap(), FP_A);
        org.conn
            .execute(
                "UPDATE users SET role='member' WHERE id=?1",
                [owner.user_id.to_string()],
            )
            .unwrap();
        assert!(matches!(
            org.enroll_node_certificate(&owner, node, FP_A),
            Err(Error::Unauthorized)
        ));
    }

    #[test]
    fn audit_failure_rolls_back_enrollment_rotation_and_revocation() {
        let (_temp, store, org_id, owner_token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let owner = org.authenticate(&owner_token).unwrap();
        let node_id = Uuid::new_v4();

        org.conn
            .execute_batch(
                "CREATE TRIGGER reject_node_certificate_enroll_audit BEFORE INSERT ON audit WHEN NEW.action='node_certificate.enrolled' BEGIN SELECT RAISE(ABORT,'fixture'); END;",
            )
            .unwrap();
        assert!(matches!(
            org.enroll_node_certificate(&owner, node_id, FP_A),
            Err(Error::Storage)
        ));
        let count: i64 = org
            .conn
            .query_row(
                "SELECT COUNT(*) FROM approved_node_certificates WHERE node_id=?1",
                [node_id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
        org.conn
            .execute_batch("DROP TRIGGER reject_node_certificate_enroll_audit;")
            .unwrap();

        let enrolled = org.enroll_node_certificate(&owner, node_id, FP_A).unwrap();
        org.conn
            .execute_batch(
                "CREATE TRIGGER reject_node_certificate_rotate_audit BEFORE INSERT ON audit WHEN NEW.action='node_certificate.rotated' BEGIN SELECT RAISE(ABORT,'fixture'); END;",
            )
            .unwrap();
        assert!(matches!(
            org.rotate_node_certificate(&owner, node_id, FP_B, enrolled.revision),
            Err(Error::Storage)
        ));
        let (fingerprint, revision): (String, i64) = org
            .conn
            .query_row(
                "SELECT sha256_fingerprint,revision FROM approved_node_certificates WHERE node_id=?1",
                [node_id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!((fingerprint.as_str(), revision), (FP_A, enrolled.revision));
        org.conn
            .execute_batch("DROP TRIGGER reject_node_certificate_rotate_audit;")
            .unwrap();

        let rotated = org
            .rotate_node_certificate(&owner, node_id, FP_B, enrolled.revision)
            .unwrap();
        org.conn
            .execute_batch(
                "CREATE TRIGGER reject_node_certificate_revoke_audit BEFORE INSERT ON audit WHEN NEW.action='node_certificate.revoked' BEGIN SELECT RAISE(ABORT,'fixture'); END;",
            )
            .unwrap();
        assert!(matches!(
            org.revoke_node_certificate(&owner, node_id, rotated.revision),
            Err(Error::Storage)
        ));
        let (state, revision, revoked_at): (String, i64, Option<i64>) = org
            .conn
            .query_row(
                "SELECT state,revision,revoked_at FROM approved_node_certificates WHERE node_id=?1",
                [node_id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(state, "approved");
        assert_eq!(revision, rotated.revision);
        assert_eq!(revoked_at, None);
        org.conn
            .execute_batch("DROP TRIGGER reject_node_certificate_revoke_audit;")
            .unwrap();
        assert!(org.verify_audit().is_ok());
    }

    #[test]
    fn certificate_der_fingerprint_matches_only_the_approved_fixed_length_pin() {
        let der = [0x30, 0x03, 0x02, 0x01, 0x00];
        let pin = ApprovedNodeCertificate {
            organization_id: Uuid::new_v4(),
            node_id: Uuid::new_v4(),
            sha256_fingerprint: "b560833d6f787af46113b96aad4dd5b5d1ae00dccc69cf30cc92bed651c56617"
                .into(),
            state: NodeCertificateState::Approved,
            revision: 2,
            updated_by: Uuid::new_v4(),
            updated_at: 1,
            revoked_by: None,
            revoked_at: None,
        };
        assert!(certificate_der_matches_pin(&der, pin.organization_id, pin.node_id, &pin).unwrap());
        assert!(
            !certificate_der_matches_pin(
                &[0x30, 0x03, 0x02, 0x01, 0x01],
                pin.organization_id,
                pin.node_id,
                &pin
            )
            .unwrap()
        );
        assert!(matches!(
            certificate_der_matches_pin(&der, Uuid::new_v4(), pin.node_id, &pin),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            certificate_der_matches_pin(&der, pin.organization_id, Uuid::new_v4(), &pin),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            certificate_der_matches_pin(&[], pin.organization_id, pin.node_id, &pin),
            Err(Error::InvalidInput)
        ));
        assert!(matches!(
            certificate_der_matches_pin(b"not DER", pin.organization_id, pin.node_id, &pin),
            Err(Error::InvalidInput)
        ));
        let mut malformed = pin.clone();
        malformed.sha256_fingerprint = "not-a-sha256".into();
        assert!(matches!(
            certificate_der_matches_pin(
                &der,
                malformed.organization_id,
                malformed.node_id,
                &malformed
            ),
            Err(Error::InvalidInput)
        ));
        let mut revoked = pin;
        revoked.state = NodeCertificateState::Revoked;
        assert!(
            !certificate_der_matches_pin(&der, revoked.organization_id, revoked.node_id, &revoked,)
                .unwrap()
        );
    }
}
