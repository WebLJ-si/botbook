ALTER TABLE collaboration_dispatch ADD COLUMN endpoint_revision INTEGER CHECK(endpoint_revision IS NULL OR endpoint_revision>0);
-- Earlier endpoint grants never authorized automatic execution; require new explicit consent.
UPDATE agent_collaboration_grants SET enabled=0 WHERE profile_id IN (SELECT id FROM profiles WHERE kind='openai_endpoint');
PRAGMA user_version=16;
