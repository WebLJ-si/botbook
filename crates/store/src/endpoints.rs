//! Owner-scoped OpenAI-compatible endpoint configuration. Secrets have no read API.
use super::{OrgStore, audit, storage, uuid, validate_actor};
pub use botbook_core::endpoint::EndpointView;
use botbook_core::{
    Error, Principal, Result, Secret, Uuid,
    endpoint::{EndpointSource, validate_endpoint},
};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

/// Full replacement. A missing key clears the stored credential, including on disabled updates.
pub struct EndpointUpdate {
    pub origin: String,
    pub model: String,
    pub source: EndpointSource,
    pub api_key: Option<Secret>,
    pub api_key_opt_in: bool,
    pub enabled: bool,
    pub expected_revision: u64,
}

/// Trusted worker configuration only. Deliberately implements neither Debug nor Serialize.
pub struct EndpointConnection {
    pub profile_id: Uuid,
    pub origin: String,
    pub model: String,
    pub source: EndpointSource,
    pub api_key: Option<Secret>,
    pub api_key_opt_in: bool,
}

/// Non-secret route observation used by the daemon's eligibility check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndpointRouteStatus {
    pub source: EndpointSource,
    pub enabled: bool,
    pub api_key_opt_in: bool,
}

fn source_key(source: EndpointSource) -> &'static str {
    match source {
        EndpointSource::Local => "local",
        EndpointSource::ApiKey => "api_key",
    }
}
fn decode_source(value: &str) -> Result<EndpointSource> {
    match value {
        "local" => Ok(EndpointSource::Local),
        "api_key" => Ok(EndpointSource::ApiKey),
        _ => Err(Error::Storage),
    }
}
fn require_owner(tx: &Transaction<'_>, actor: &Principal, profile: Uuid) -> Result<()> {
    let (owner, kind): (String, String) = tx
        .query_row(
            "SELECT owner_user_id,kind FROM profiles WHERE id=?1",
            [profile.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(storage)?
        .ok_or(Error::NotFound)?;
    if owner != actor.user_id.to_string() {
        return Err(Error::Forbidden);
    }
    if kind != "openai_endpoint" {
        return Err(Error::InvalidInput);
    }
    Ok(())
}
fn binding(tx: &Transaction<'_>, profile: Uuid, owner: Uuid) -> Result<String> {
    let organization: String = tx
        .query_row("SELECT id FROM organization LIMIT 1", [], |row| row.get(0))
        .map_err(storage)?;
    Ok(format!(
        "botbook/openai-endpoint/api-key/v1/{organization}/{profile}/{owner}"
    ))
}
fn view(tx: &Transaction<'_>, profile: Uuid) -> Result<Option<EndpointView>> {
    let mut statement=tx.prepare("SELECT origin,model,source,enabled,api_key_encrypted IS NOT NULL,api_key_opt_in,revision FROM profile_endpoints WHERE profile_id=?1").map_err(storage)?;
    let mut rows = statement.query([profile.to_string()]).map_err(storage)?;
    let Some(row) = rows.next().map_err(storage)? else {
        return Ok(None);
    };
    Ok(Some(EndpointView {
        profile_id: profile,
        origin: row.get(0).map_err(storage)?,
        model: row.get(1).map_err(storage)?,
        source: decode_source(&row.get::<_, String>(2).map_err(storage)?)?,
        enabled: row.get(3).map_err(storage)?,
        api_key_configured: row.get(4).map_err(storage)?,
        api_key_opt_in: row.get(5).map_err(storage)?,
        revision: u64::try_from(row.get::<_, i64>(6).map_err(storage)?).map_err(storage)?,
    }))
}
impl OrgStore {
    /// Read only routing status for a profile named in this running task's frozen snapshot.
    /// This does not expose its origin, model or credential.
    pub fn endpoint_route_status_for_task(
        &mut self,
        task: Uuid,
        profile: Uuid,
    ) -> Result<Option<EndpointRouteStatus>> {
        let profile_view = self.route_profile_for_task(task, profile)?;
        if profile_view.kind != botbook_core::DriverKind::OpenAiEndpoint {
            return Ok(None);
        }
        let status = self
            .conn
            .query_row(
                "SELECT source,enabled,api_key_opt_in FROM profile_endpoints WHERE profile_id=?1 AND owner_user_id=?2",
                params![profile.to_string(), profile_view.owner_user_id.to_string()],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, bool>(1)?,
                        row.get::<_, bool>(2)?,
                    ))
                },
            )
            .optional()
            .map_err(storage)?;
        status
            .map(|(source, enabled, api_key_opt_in)| {
                Ok(EndpointRouteStatus {
                    source: decode_source(&source)?,
                    enabled,
                    api_key_opt_in,
                })
            })
            .transpose()
    }
    pub fn endpoint(&self, actor: &Principal, profile: Uuid) -> Result<Option<EndpointView>> {
        actor.read(false)?;
        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        validate_actor(&tx, actor)?;
        require_owner(&tx, actor, profile)?;
        view(&tx, profile)
    }
    pub fn set_endpoint(
        &mut self,
        actor: &Principal,
        profile: Uuid,
        update: &EndpointUpdate,
    ) -> Result<EndpointView> {
        actor.write()?;
        let expected = i64::try_from(update.expected_revision).map_err(|_| Error::InvalidInput)?;
        let next = expected.checked_add(1).ok_or(Error::InvalidInput)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        validate_actor(&tx, actor)?;
        require_owner(&tx, actor, profile)?;
        let origin = validate_endpoint(
            &update.origin,
            &update.model,
            update.source,
            update.api_key.as_ref(),
            update.api_key_opt_in,
            update.enabled,
        )?;
        let current: Option<i64> = tx
            .query_row(
                "SELECT revision FROM profile_endpoints WHERE profile_id=?1",
                [profile.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage)?;
        if current.unwrap_or(0) != expected {
            return Err(Error::Conflict);
        }
        let credential = update
            .api_key
            .as_ref()
            .map(|key| {
                self.key
                    .seal(key, binding(&tx, profile, actor.user_id)?.as_bytes())
            })
            .transpose()?;
        tx.execute("INSERT INTO profile_endpoints(profile_id,owner_user_id,origin,model,source,api_key_encrypted,api_key_opt_in,enabled,revision) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9) ON CONFLICT(profile_id) DO UPDATE SET owner_user_id=excluded.owner_user_id,origin=excluded.origin,model=excluded.model,source=excluded.source,api_key_encrypted=excluded.api_key_encrypted,api_key_opt_in=excluded.api_key_opt_in,enabled=excluded.enabled,revision=excluded.revision",params![profile.to_string(),actor.user_id.to_string(),origin,update.model,source_key(update.source),credential,update.api_key_opt_in,update.enabled,next]).map_err(storage)?;
        // Consent applies to this exact configuration, never a later model/origin/credential.
        let revoked = tx
            .execute(
                "UPDATE agent_collaboration_grants SET enabled=0 WHERE profile_id=?1 AND enabled=1",
                [profile.to_string()],
            )
            .map_err(storage)?;
        if revoked > 0 {
            audit(
                &tx,
                &actor.user_id.to_string(),
                "collaboration.endpoint_grants_revoked",
                &profile.to_string(),
            )?;
        }
        audit(
            &tx,
            &actor.user_id.to_string(),
            "profile.endpoint_updated",
            &profile.to_string(),
        )?;
        let result = view(&tx, profile)?.ok_or(Error::Storage)?;
        tx.commit().map_err(storage)?;
        Ok(result)
    }
    /// Validate current owner, role, captured profile and collaboration authority before decryption.
    pub fn endpoint_for_task(&mut self, task: Uuid) -> Result<EndpointConnection> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let (profile, user): (String, String) = tx
            .query_row(
                "SELECT e.profile_id,t.created_by FROM tasks t JOIN execution_attempts e ON e.task_id=t.id AND e.state='running' WHERE t.id=?1 AND t.state='running'",
                [task.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::NotFound)?;
        let profile = uuid(profile)?;
        let user = uuid(user)?;
        super::profiles::authorize_profile_use(&tx, user, profile)?;
        super::collaboration::authorize_collaboration_task(&tx, task)?;
        let kind: String = tx
            .query_row(
                "SELECT kind FROM profiles WHERE id=?1",
                [profile.to_string()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if kind != "openai_endpoint" {
            return Err(Error::InvalidInput);
        }
        let Some(metadata) = view(&tx, profile)? else {
            return Err(Error::DriverUnavailable);
        };
        if !metadata.enabled {
            return Err(Error::DriverUnavailable);
        }
        if metadata.source == EndpointSource::ApiKey {
            let snapshot: String = tx
                .query_row(
                    "SELECT route_snapshot FROM tasks WHERE id=?1 AND state='running'",
                    [task.to_string()],
                    |row| row.get(0),
                )
                .map_err(storage)?;
            let route: botbook_core::routing::AgentRouteConfig =
                serde_json::from_str(&snapshot).map_err(storage)?;
            let link_opt_in = route
                .links
                .iter()
                .find(|link| link.profile_id == profile)
                .and_then(|link| link.api_key_opt_in);
            if !metadata.api_key_opt_in
                || route.policy.api_key_opt_in != Some(true)
                || link_opt_in != Some(true)
            {
                return Err(Error::Forbidden);
            }
        }
        let (configured_owner, encrypted): (String, Option<Vec<u8>>) = tx
            .query_row(
                "SELECT owner_user_id,api_key_encrypted FROM profile_endpoints WHERE profile_id=?1",
                [profile.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(storage)?;
        if configured_owner != user.to_string() {
            return Err(Error::Forbidden);
        }
        let api_key = encrypted
            .map(|value| {
                self.key
                    .open(&value, binding(&tx, profile, user)?.as_bytes())
            })
            .transpose()?;
        validate_endpoint(
            &metadata.origin,
            &metadata.model,
            metadata.source,
            api_key.as_ref(),
            metadata.api_key_opt_in,
            true,
        )?;
        let result = EndpointConnection {
            profile_id: profile,
            origin: metadata.origin,
            model: metadata.model,
            source: metadata.source,
            api_key,
            api_key_opt_in: metadata.api_key_opt_in,
        };
        tx.commit().map_err(storage)?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{DriverKind, EnqueueRequest, Execution, Role, Scope};

    fn update(source: EndpointSource, enabled: bool) -> EndpointUpdate {
        EndpointUpdate {
            origin: if source == EndpointSource::Local {
                "http://127.0.0.1:1234/"
            } else {
                "https://api.example.test/"
            }
            .into(),
            model: "fixture model".into(),
            source,
            api_key: None,
            api_key_opt_in: false,
            enabled,
            expected_revision: 0,
        }
    }
    fn profile(db: &mut OrgStore, actor: &Principal, name: &str) -> Uuid {
        db.create_profile(actor, name, DriverKind::OpenAiEndpoint, false)
            .unwrap()
            .id
    }
    fn admin(db: &mut OrgStore, owner: &Principal, name: &str) -> Principal {
        let token = db
            .create_user(
                owner,
                name,
                &Secret::new("synthetic fixture password".into()),
                Role::Admin,
                Scope::Admin,
            )
            .unwrap();
        db.authenticate(&token).unwrap()
    }
    fn task(db: &mut OrgStore, actor: &Principal, profile: Uuid, name: &str) -> Uuid {
        let agent = db.create_agent(actor, name, profile).unwrap();
        db.set_agent_route(
            actor,
            agent.id,
            vec![botbook_core::routing::ChainLink {
                profile_id: profile,
                mode: botbook_core::routing::LinkMode::Auto,
                api_key_opt_in: Some(true),
                hours: None,
                usage: None,
            }],
            botbook_core::routing::BotPolicy {
                availability: botbook_core::routing::AvailabilityMode::OnlyAvailable,
                api_key_opt_in: Some(true),
            },
            0,
        )
        .unwrap();
        db.enqueue_request(
            actor,
            &EnqueueRequest {
                input: "synthetic input",
                shared: false,
                approval: false,
                key: name,
                execution: &Execution::Agent,
                agent_id: Some(agent.id),
                session_id: None,
                channel_id: None,
            },
        )
        .unwrap()
        .id
    }
    #[test]
    fn configuration_is_absent_by_default_owner_only_and_revision_checked() {
        let (_dir, store, id, token) = crate::tests::fixture();
        let mut db = store.open(id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let other = admin(&mut db, &owner, "other-admin");
        let profile = profile(&mut db, &owner, "local-endpoint");
        assert!(db.endpoint(&owner, profile).unwrap().is_none());
        assert!(matches!(
            db.endpoint(&other, profile),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            db.set_endpoint(&other, profile, &update(EndpointSource::Local, false)),
            Err(Error::Forbidden)
        ));
        let view = db
            .set_endpoint(&owner, profile, &update(EndpointSource::Local, false))
            .unwrap();
        assert!(!view.enabled);
        assert!(!view.api_key_configured);
        assert!(!view.api_key_opt_in);
        assert_eq!(view.origin, "http://127.0.0.1:1234");
        assert_eq!(view.revision, 1);
        assert!(matches!(
            db.set_endpoint(&owner, profile, &update(EndpointSource::Local, false)),
            Err(Error::Conflict)
        ));
        let mut next = update(EndpointSource::Local, true);
        next.expected_revision = 1;
        assert_eq!(db.set_endpoint(&owner, profile, &next).unwrap().revision, 2);
        next.expected_revision = u64::MAX;
        assert!(matches!(
            db.set_endpoint(&owner, profile, &next),
            Err(Error::InvalidInput)
        ));
        let mock = db
            .agents(&owner)
            .unwrap()
            .into_iter()
            .find(|a| a.name == "lead")
            .unwrap()
            .profile_id;
        assert!(matches!(
            db.endpoint(&owner, mock),
            Err(Error::InvalidInput)
        ));
        db.conn
            .execute(
                "UPDATE tokens SET revoked=1 WHERE id=?1",
                [owner.token_id.to_string()],
            )
            .unwrap();
        assert!(matches!(
            db.endpoint(&owner, profile),
            Err(Error::Unauthorized)
        ));
        next.expected_revision = 2;
        assert!(matches!(
            db.set_endpoint(&owner, profile, &next),
            Err(Error::Unauthorized)
        ));
        db.verify_audit().unwrap();
    }
    #[test]
    fn api_key_is_encrypted_hidden_and_full_replacement_clears_it() {
        let (_dir, store, id, token) = crate::tests::fixture();
        let mut db = store.open(id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let profile = profile(&mut db, &owner, "api-endpoint");
        let mut setting = update(EndpointSource::ApiKey, false);
        let staged = db.set_endpoint(&owner, profile, &setting).unwrap();
        assert!(!staged.enabled && !staged.api_key_configured && !staged.api_key_opt_in);
        setting.expected_revision = 1;
        setting.enabled = true;
        assert!(matches!(
            db.set_endpoint(&owner, profile, &setting),
            Err(Error::Forbidden)
        ));
        setting.api_key = Some(Secret::new("synthetic-endpoint-key-DO-NOT-EXPOSE".into()));
        assert!(matches!(
            db.set_endpoint(&owner, profile, &setting),
            Err(Error::Forbidden)
        ));
        setting.api_key_opt_in = true;
        let configured = db.set_endpoint(&owner, profile, &setting).unwrap();
        assert!(configured.api_key_configured && configured.enabled && configured.api_key_opt_in);
        let json = serde_json::to_string(&configured).unwrap();
        assert!(!json.contains("synthetic-endpoint-key"));
        assert!(!format!("{configured:?}").contains("synthetic-endpoint-key"));
        let encrypted: Vec<u8> = db
            .conn
            .query_row(
                "SELECT api_key_encrypted FROM profile_endpoints WHERE profile_id=?1",
                [profile.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert!(
            !encrypted
                .windows("synthetic-endpoint-key".len())
                .any(|part| part == b"synthetic-endpoint-key")
        );
        let task = task(&mut db, &owner, profile, "api-job");
        assert!(matches!(db.endpoint_for_task(task), Err(Error::NotFound)));
        assert_eq!(db.claim().unwrap().unwrap().id, task);
        assert_eq!(
            db.endpoint_for_task(task)
                .unwrap()
                .api_key
                .unwrap()
                .expose(),
            "synthetic-endpoint-key-DO-NOT-EXPOSE"
        );
        let no_consent_agent = db
            .create_agent(&owner, "missing-api-route-consent", profile)
            .unwrap();
        let no_consent_task = db
            .enqueue_request(
                &owner,
                &EnqueueRequest {
                    input: "synthetic input",
                    shared: false,
                    approval: false,
                    key: "missing-api-route-consent",
                    execution: &Execution::Agent,
                    agent_id: Some(no_consent_agent.id),
                    session_id: None,
                    channel_id: None,
                },
            )
            .unwrap()
            .id;
        assert_eq!(db.claim().unwrap().unwrap().id, no_consent_task);
        assert!(matches!(
            db.endpoint_for_task(no_consent_task),
            Err(Error::Forbidden)
        ));
        db.fail(no_consent_task, &Error::Forbidden).unwrap();
        let mut cleared = update(EndpointSource::ApiKey, false);
        cleared.expected_revision = 2;
        let view = db.set_endpoint(&owner, profile, &cleared).unwrap();
        assert!(!view.api_key_configured && !view.enabled);
        assert!(matches!(
            db.endpoint_for_task(task),
            Err(Error::DriverUnavailable)
        ));
        let credential: Option<Vec<u8>> = db
            .conn
            .query_row(
                "SELECT api_key_encrypted FROM profile_endpoints WHERE profile_id=?1",
                [profile.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert!(credential.is_none());
        db.verify_audit().unwrap();
    }
    #[test]
    fn worker_rechecks_owner_role_consent_and_profile_bound_ciphertext() {
        let (_dir, store, id, token) = crate::tests::fixture();
        let mut db = store.open(id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let first = profile(&mut db, &owner, "first-api");
        let second = profile(&mut db, &owner, "second-api");
        let mut setting = update(EndpointSource::ApiKey, true);
        setting.api_key = Some(Secret::new("fixture-key".into()));
        setting.api_key_opt_in = true;
        db.set_endpoint(&owner, first, &setting).unwrap();
        db.set_endpoint(&owner, second, &setting).unwrap();
        let task = task(&mut db, &owner, second, "bound-api-job");
        db.claim().unwrap().unwrap();
        assert!(db.endpoint_for_task(task).is_ok());
        db.conn
            .execute(
                "UPDATE users SET role='reader' WHERE id=?1",
                [owner.user_id.to_string()],
            )
            .unwrap();
        assert!(matches!(db.endpoint_for_task(task), Err(Error::Forbidden)));
        db.conn
            .execute(
                "UPDATE users SET role='owner' WHERE id=?1",
                [owner.user_id.to_string()],
            )
            .unwrap();
        // Direct fixture corruption cannot copy one profile's encrypted credential to another.
        db.conn.execute("UPDATE profile_endpoints SET api_key_encrypted=(SELECT api_key_encrypted FROM profile_endpoints WHERE profile_id=?1) WHERE profile_id=?2",params![first.to_string(),second.to_string()]).unwrap();
        assert!(matches!(db.endpoint_for_task(task), Err(Error::Storage)));
        let mut cleared = update(EndpointSource::ApiKey, false);
        cleared.expected_revision = 1;
        db.set_endpoint(&owner, second, &cleared).unwrap();
        assert!(matches!(
            db.endpoint_for_task(task),
            Err(Error::DriverUnavailable)
        ));
    }
    #[test]
    fn malformed_endpoint_values_never_persist() {
        let (_dir, store, id, token) = crate::tests::fixture();
        let mut db = store.open(id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let profile = profile(&mut db, &owner, "validation-endpoint");
        for origin in [
            "http://localhost:1234",
            "http://127.1:1234",
            "http://2130706433",
            "http://0x7f000001",
            "http://%31%32%37.0.0.1",
            "http://192.168.1.1",
            "http://user@127.0.0.1",
            "http://127.0.0.1/other",
            "http://127.0.0.1?",
            "http://127.0.0.1#",
            "http://127.0.0.1:0",
            "http://[::1]\\other",
        ] {
            let mut setting = update(EndpointSource::Local, false);
            setting.origin = origin.into();
            assert!(
                db.set_endpoint(&owner, profile, &setting).is_err(),
                "{origin}"
            );
            assert!(db.endpoint(&owner, profile).unwrap().is_none());
        }
        for key in ["", "space key", "newline\nkey", "unicode-€"] {
            let mut setting = update(EndpointSource::ApiKey, false);
            setting.api_key = Some(Secret::new(key.into()));
            assert!(matches!(
                db.set_endpoint(&owner, profile, &setting),
                Err(Error::InvalidInput)
            ));
        }
        let mut setting = update(EndpointSource::Local, false);
        setting.model = "bad\nmodel".into();
        assert!(matches!(
            db.set_endpoint(&owner, profile, &setting),
            Err(Error::InvalidInput)
        ));
        assert!(db.endpoint(&owner, profile).unwrap().is_none());
    }
    #[test]
    fn failed_audit_rolls_back_endpoint_configuration_and_secret_replacement() {
        let (_dir, store, id, token) = crate::tests::fixture();
        let mut db = store.open(id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let profile = profile(&mut db, &owner, "rollback-endpoint");
        db.conn.execute_batch("CREATE TRIGGER reject_endpoint_audit BEFORE INSERT ON audit WHEN NEW.action='profile.endpoint_updated' BEGIN SELECT RAISE(ABORT,'fixture_audit_failure'); END;").unwrap();
        let mut setting = update(EndpointSource::ApiKey, true);
        setting.api_key = Some(Secret::new("fixture-key".into()));
        setting.api_key_opt_in = true;
        assert!(matches!(
            db.set_endpoint(&owner, profile, &setting),
            Err(Error::Storage)
        ));
        assert!(db.endpoint(&owner, profile).unwrap().is_none());
        db.conn
            .execute_batch("DROP TRIGGER reject_endpoint_audit")
            .unwrap();
        db.set_endpoint(&owner, profile, &setting).unwrap();
        let task = task(&mut db, &owner, profile, "rollback-secret-job");
        db.claim().unwrap().unwrap();
        db.conn.execute_batch("CREATE TRIGGER reject_endpoint_audit BEFORE INSERT ON audit WHEN NEW.action='profile.endpoint_updated' BEGIN SELECT RAISE(ABORT,'fixture_audit_failure'); END;").unwrap();
        setting.expected_revision = 1;
        setting.api_key = Some(Secret::new("replacement-key".into()));
        assert!(matches!(
            db.set_endpoint(&owner, profile, &setting),
            Err(Error::Storage)
        ));
        assert_eq!(db.endpoint(&owner, profile).unwrap().unwrap().revision, 1);
        assert_eq!(
            db.endpoint_for_task(task)
                .unwrap()
                .api_key
                .unwrap()
                .expose(),
            "fixture-key"
        );
        db.verify_audit().unwrap();
    }
    fn collaboration_fixture(db: &mut OrgStore, actor: &Principal) -> (Uuid, Uuid, Uuid) {
        let profile = profile(db, actor, "collaboration-endpoint");
        let agent = db.agents(actor).unwrap()[0].id;
        db.rebind_agent(actor, agent, profile).unwrap();
        let room = db
            .create_group_room(actor, "local-model-room", &[agent])
            .unwrap();
        db.post_human_message(actor, room.id, "local-root", "Discuss local work", None)
            .unwrap();
        let mut policy = db.proactive_collaboration_policy(actor).unwrap();
        policy.enabled = true;
        policy.max_turns = 1;
        db.set_proactive_collaboration_policy(actor, &policy)
            .unwrap();
        db.conn
            .execute(
                "UPDATE proactive_collaboration_policy SET last_proactive_at=?1",
                [super::super::now().unwrap()],
            )
            .unwrap();
        (profile, agent, room.id)
    }

    #[test]
    fn local_collaboration_needs_enabled_settings_and_explicit_owner_consent_not_paid_quota() {
        let (_dir, store, id, token) = crate::tests::fixture();
        let mut db = store.open(id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let (profile, agent, room) = collaboration_fixture(&mut db, &owner);
        assert!(matches!(
            db.set_agent_collaboration_consent(&owner, agent, true),
            Err(Error::InvalidInput)
        ));
        assert_eq!(db.dispatch_collaboration(None).unwrap(), 0);
        db.set_endpoint(&owner, profile, &update(EndpointSource::Local, true))
            .unwrap();
        assert_eq!(db.dispatch_collaboration(None).unwrap(), 0);
        let other = admin(&mut db, &owner, "other-collaboration-admin");
        assert!(matches!(
            db.set_agent_collaboration_consent(&other, agent, true),
            Err(Error::Forbidden)
        ));
        db.set_agent_collaboration_consent(&owner, agent, true)
            .unwrap();
        assert_eq!(db.dispatch_collaboration(None).unwrap(), 1);
        let task = db.claim().unwrap().unwrap();
        assert_eq!(task.profile_id, profile);
        assert!(db.endpoint_for_task(task.id).is_ok());
        assert!(
            db.complete_collaboration_task(task.id, "local fixture answer")
                .unwrap()
        );
        assert!(
            db.room_messages(&owner, room, None, 20)
                .unwrap()
                .messages
                .iter()
                .any(|message| message.content == "local fixture answer")
        );
        db.verify_audit().unwrap();
    }

    #[test]
    fn endpoint_changes_revoke_consent_and_cannot_resurrect_old_collaboration_after_regrant_or_restart()
     {
        let (_dir, store, id, token) = crate::tests::fixture();
        let mut db = store.open(id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let (profile, agent, room) = collaboration_fixture(&mut db, &owner);
        let mut settings = update(EndpointSource::Local, true);
        db.set_endpoint(&owner, profile, &settings).unwrap();
        db.set_agent_collaboration_consent(&owner, agent, true)
            .unwrap();
        assert_eq!(db.dispatch_collaboration(None).unwrap(), 1);
        let task = db.claim().unwrap().unwrap();
        assert!(db.endpoint_for_task(task.id).is_ok());
        settings.expected_revision = 1;
        settings.model = "replacement model".into();
        db.set_endpoint(&owner, profile, &settings).unwrap();
        let enabled: bool = db
            .conn
            .query_row(
                "SELECT enabled FROM agent_collaboration_grants WHERE agent_id=?1",
                [agent.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!enabled);
        assert!(matches!(
            db.endpoint_for_task(task.id),
            Err(Error::Forbidden)
        ));
        db.set_agent_collaboration_consent(&owner, agent, true)
            .unwrap();
        drop(db);
        let mut db = store.open(id).unwrap();
        assert!(matches!(
            db.endpoint_for_task(task.id),
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            db.complete_collaboration_task(task.id, "must not publish"),
            Err(Error::Forbidden)
        ));
        assert_eq!(
            db.room_messages(&owner, room, None, 20)
                .unwrap()
                .messages
                .len(),
            1
        );
        db.verify_audit().unwrap();
    }

    #[test]
    fn paid_endpoints_remain_excluded_and_failed_update_preserves_local_consent() {
        let (_dir, store, id, token) = crate::tests::fixture();
        let mut db = store.open(id).unwrap();
        let owner = db.authenticate(&token).unwrap();
        let (profile, agent, _) = collaboration_fixture(&mut db, &owner);
        db.set_endpoint(&owner, profile, &update(EndpointSource::Local, true))
            .unwrap();
        db.set_agent_collaboration_consent(&owner, agent, true)
            .unwrap();
        let mut paid = update(EndpointSource::ApiKey, true);
        paid.api_key = Some(Secret::new("fixture-paid-key".into()));
        paid.api_key_opt_in = true;
        paid.expected_revision = 1;
        db.conn.execute_batch("CREATE TRIGGER reject_local_grant_audit BEFORE INSERT ON audit WHEN NEW.action='collaboration.endpoint_grants_revoked' BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
        assert!(matches!(
            db.set_endpoint(&owner, profile, &paid),
            Err(Error::Storage)
        ));
        assert_eq!(db.endpoint(&owner, profile).unwrap().unwrap().revision, 1);
        let enabled: bool = db
            .conn
            .query_row(
                "SELECT enabled FROM agent_collaboration_grants WHERE agent_id=?1",
                [agent.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert!(enabled);
        db.conn
            .execute_batch("DROP TRIGGER reject_local_grant_audit")
            .unwrap();
        db.set_endpoint(&owner, profile, &paid).unwrap();
        assert!(matches!(
            db.set_agent_collaboration_consent(&owner, agent, true),
            Err(Error::InvalidInput)
        ));
        // Even corrupted legacy consent cannot turn the subscription policy into API spending consent.
        db.conn
            .execute(
                "UPDATE agent_collaboration_grants SET enabled=1 WHERE agent_id=?1",
                [agent.to_string()],
            )
            .unwrap();
        assert_eq!(db.dispatch_collaboration(Some(100)).unwrap(), 0);
        db.verify_audit().unwrap();
    }

    fn version_thirteen_database() -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        for migration in [
            include_str!("../migrations/001.sql"),
            include_str!("../migrations/002-identity.sql"),
            include_str!("../migrations/003-mfa.sql"),
            include_str!("../migrations/004-mechanical.sql"),
            include_str!("../migrations/005-profiles.sql"),
            include_str!("../migrations/006-sessions.sql"),
            include_str!("../migrations/007-telegram.sql"),
            include_str!("../migrations/008-telegram-delivery.sql"),
            include_str!("../migrations/009-profile-owners.sql"),
            include_str!("../migrations/010-collaboration.sql"),
            include_str!("../migrations/011-collaboration-dispatch.sql"),
            include_str!("../migrations/012-manual-bridges.sql"),
            include_str!("../migrations/013-task-usage.sql"),
        ] {
            conn.execute_batch(migration).unwrap();
        }
        conn.execute_batch("INSERT INTO organization VALUES('fixture-org','Fixture'); INSERT INTO users VALUES('fixture-user','owner','fixture-hash','owner'); INSERT INTO profiles(id,kind,name,owner_user_id) VALUES('fixture-profile','mock','fixture','fixture-user'); INSERT INTO agents VALUES('fixture-agent','fixture-profile','lead'); INSERT INTO tasks(id,input,state,requires_approval,created_by,idempotency_key,created_at,agent_id,profile_id,enqueue_seq) VALUES('fixture-task','fixture','completed',0,'fixture-user','fixture-key',1,'fixture-agent','fixture-profile',1);").unwrap();
        conn
    }
    #[test]
    fn version_fifteen_upgrade_revokes_legacy_endpoint_grants_and_preserves_other_grants() {
        let conn = version_thirteen_database();
        conn.execute_batch(include_str!("../migrations/014-openai-endpoints.sql"))
            .unwrap();
        conn.execute_batch(include_str!("../migrations/015-task-list.sql"))
            .unwrap();
        conn.execute_batch("INSERT INTO tokens(id,user_id,hash,scope,expires_at) VALUES('fixture-token','fixture-user','fixture-token-hash','admin',9999999999); INSERT INTO profiles(id,kind,name,owner_user_id) VALUES('endpoint-profile','openai_endpoint','endpoint','fixture-user'); INSERT INTO agents VALUES('endpoint-agent','endpoint-profile','endpoint'); INSERT INTO agent_collaboration_grants VALUES('fixture-agent','fixture-profile','fixture-user','fixture-token',1); INSERT INTO agent_collaboration_grants VALUES('endpoint-agent','endpoint-profile','fixture-user','fixture-token',1);").unwrap();
        conn.execute_batch(include_str!(
            "../migrations/016-local-endpoint-collaboration.sql"
        ))
        .unwrap();
        for (agent, expected) in [("fixture-agent", true), ("endpoint-agent", false)] {
            let enabled: bool = conn
                .query_row(
                    "SELECT enabled FROM agent_collaboration_grants WHERE agent_id=?1",
                    [agent],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(enabled, expected);
        }
        assert_eq!(
            conn.pragma_query_value::<i64, _>(None, "user_version", |row| row.get(0))
                .unwrap(),
            16
        );
    }
    #[test]
    fn version_thirteen_upgrade_preserves_ledger_rows_constraints_and_high_water() {
        let mut conn = version_thirteen_database();
        conn.execute_batch("INSERT INTO execution_attempts(sequence,id,task_id,agent_id,profile_id,driver_kind,state,started_at,finished_at,measurement,input_tokens,cached_input_tokens,output_tokens) VALUES(7,'retained-attempt','fixture-task','fixture-agent','fixture-profile','codex_cli','completed',10,20,'provider_reported',100,40,7); INSERT INTO execution_attempts(sequence,id,task_id,agent_id,profile_id,driver_kind,state,started_at,finished_at,measurement) VALUES(90,'deleted-attempt','fixture-task','fixture-agent','fixture-profile','claude_cli','failed',20,30,'unavailable'); DELETE FROM execution_attempts WHERE sequence=90;").unwrap();
        let tx = conn.transaction().unwrap();
        tx.execute_batch(include_str!("../migrations/014-openai-endpoints.sql"))
            .unwrap();
        tx.commit().unwrap();
        assert_eq!(
            conn.pragma_query_value::<i64, _>(None, "user_version", |row| row.get(0))
                .unwrap(),
            14
        );
        let retained:(i64,String,String,String,i64,i64,i64)=conn.query_row("SELECT sequence,id,driver_kind,state,input_tokens,cached_input_tokens,output_tokens FROM execution_attempts",[],|row|Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?,row.get(5)?,row.get(6)?))).unwrap();
        assert_eq!(
            retained,
            (
                7,
                "retained-attempt".into(),
                "codex_cli".into(),
                "completed".into(),
                100,
                40,
                7
            )
        );
        let sequence: i64 = conn
            .query_row(
                "SELECT seq FROM sqlite_sequence WHERE name='execution_attempts'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(sequence, 90);
        conn.execute_batch("INSERT INTO execution_attempts(id,task_id,agent_id,profile_id,driver_kind,state,started_at,measurement) VALUES('new-endpoint-attempt','fixture-task','fixture-agent','fixture-profile','openai_endpoint','running',40,'unavailable');").unwrap();
        assert_eq!(conn.last_insert_rowid(), 91);
        assert!(
            conn.execute(
                "UPDATE execution_attempts SET id='changed' WHERE sequence=91",
                []
            )
            .is_err()
        );
        assert!(
            conn.execute(
                "UPDATE execution_attempts SET input_tokens=101 WHERE sequence=7",
                []
            )
            .is_err()
        );
        assert!(
            conn.execute(
                "UPDATE execution_attempts SET state='failed' WHERE sequence=7",
                []
            )
            .is_err()
        );
        assert!(conn.execute_batch("INSERT INTO execution_attempts(id,task_id,agent_id,profile_id,driver_kind,state,started_at,measurement) VALUES('duplicate-running','fixture-task','fixture-agent','fixture-profile','openai_endpoint','running',40,'unavailable');").is_err());
        for name in [
            "execution_attempt_active",
            "execution_attempt_profile",
            "execution_attempt_agent",
            "execution_attempt_identity_immutable",
            "execution_attempt_measurement_immutable",
            "execution_attempt_terminal_immutable",
        ] {
            let exists: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name=?1)",
                    [name],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(exists, "{name}");
        }
        let foreign_key_errors: i64 = conn
            .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(foreign_key_errors, 0);
    }
    #[test]
    fn empty_ledger_upgrade_keeps_deleted_sequence_high_water() {
        let mut conn = version_thirteen_database();
        conn.execute_batch("INSERT INTO execution_attempts(sequence,id,task_id,agent_id,profile_id,driver_kind,state,started_at,finished_at,measurement) VALUES(77,'deleted-only-attempt','fixture-task','fixture-agent','fixture-profile','mock','completed',10,20,'not_applicable'); DELETE FROM execution_attempts;").unwrap();
        let tx = conn.transaction().unwrap();
        tx.execute_batch(include_str!("../migrations/014-openai-endpoints.sql"))
            .unwrap();
        tx.commit().unwrap();
        conn.execute_batch("INSERT INTO execution_attempts(id,task_id,agent_id,profile_id,driver_kind,state,started_at,measurement) VALUES('new-attempt','fixture-task','fixture-agent','fixture-profile','openai_endpoint','running',30,'unavailable');").unwrap();
        assert_eq!(conn.last_insert_rowid(), 78);
    }
}
