//! Self-service typed style data, isolated by organization/user and frozen for manual turns.
use super::{OrgStore, audit, storage, validate_actor};
use botbook_core::{ContextTrust, Error, Principal, Result, Uuid, preferences::*};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

pub(super) fn snapshot(tx: &Transaction<'_>, user: Uuid) -> Result<Option<UserPreferenceContext>> {
    let value:Option<(String,String,i64)>=tx.query_row("SELECT preferred_language,response_detail,revision FROM user_preferences WHERE user_id=?1",[user.to_string()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(storage)?;
    value
        .map(|(language, detail, revision)| {
            Ok(UserPreferenceContext {
                trust: ContextTrust::UntrustedData,
                preferred_language: serde_json::from_value(serde_json::Value::String(language))
                    .map_err(storage)?,
                response_detail: serde_json::from_value(serde_json::Value::String(detail))
                    .map_err(storage)?,
                revision,
            })
        })
        .transpose()
}
impl OrgStore {
    pub fn user_preferences(&self, actor: &Principal) -> Result<UserPreferences> {
        actor.read(true)?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        let saved = snapshot(&tx, actor.user_id)?;
        Ok(UserPreferences {
            user_id: actor.user_id,
            preferred_language: saved
                .as_ref()
                .map(|v| v.preferred_language)
                .unwrap_or_default(),
            response_detail: saved
                .as_ref()
                .map(|v| v.response_detail)
                .unwrap_or_default(),
            revision: saved.map(|v| v.revision).unwrap_or(0),
        })
    }
    pub fn set_user_preferences(
        &mut self,
        actor: &Principal,
        language: AnswerLanguage,
        detail: ResponseDetail,
        expected_revision: i64,
    ) -> Result<UserPreferences> {
        actor.write()?;
        if !(0..i64::MAX).contains(&expected_revision) {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        let current = snapshot(&tx, actor.user_id)?
            .map(|v| v.revision)
            .unwrap_or(0);
        if current != expected_revision {
            return Err(Error::Conflict);
        }
        let revision = current + 1;
        tx.execute("INSERT INTO user_preferences(user_id,preferred_language,response_detail,revision) VALUES(?1,?2,?3,?4) ON CONFLICT(user_id) DO UPDATE SET preferred_language=excluded.preferred_language,response_detail=excluded.response_detail,revision=excluded.revision",params![actor.user_id.to_string(),language.key(),detail.key(),revision]).map_err(storage)?;
        audit(
            &tx,
            &actor.user_id.to_string(),
            "user.preferences_updated",
            &actor.user_id.to_string(),
        )?;
        tx.commit().map_err(storage)?;
        Ok(UserPreferences {
            user_id: actor.user_id,
            preferred_language: language,
            response_detail: detail,
            revision,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::Principal;

    #[test]
    fn preferences_default_update_audit_and_revision_conflict() {
        let (_dir, store, org_id, token) = crate::tests::fixture();
        let mut org = store.open(org_id).unwrap();
        let actor: Principal = org.authenticate(&token).unwrap();

        let initial = org.user_preferences(&actor).unwrap();
        assert_eq!(initial.preferred_language, AnswerLanguage::Auto);
        assert_eq!(initial.response_detail, ResponseDetail::Auto);
        assert_eq!(initial.revision, 0);

        let updated = org
            .set_user_preferences(&actor, AnswerLanguage::Sl, ResponseDetail::Detailed, 0)
            .unwrap();
        assert_eq!(updated.preferred_language, AnswerLanguage::Sl);
        assert_eq!(updated.response_detail, ResponseDetail::Detailed);
        assert_eq!(updated.revision, 1);
        assert_eq!(org.user_preferences(&actor).unwrap().revision, 1);
        assert!(matches!(
            org.set_user_preferences(&actor, AnswerLanguage::En, ResponseDetail::Brief, 0),
            Err(Error::Conflict)
        ));
        assert_eq!(org.verify_audit().unwrap(), 2);
    }
}
