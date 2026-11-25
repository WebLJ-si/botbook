CREATE TABLE profile_token_prices (
    profile_id TEXT PRIMARY KEY REFERENCES profiles(id),
    revision INTEGER NOT NULL CHECK(revision > 0),
    input_eur_micros_per_million INTEGER NOT NULL CHECK(input_eur_micros_per_million BETWEEN 0 AND 1000000000000),
    cached_input_eur_micros_per_million INTEGER NOT NULL CHECK(cached_input_eur_micros_per_million BETWEEN 0 AND 1000000000000),
    output_eur_micros_per_million INTEGER NOT NULL CHECK(output_eur_micros_per_million BETWEEN 0 AND 1000000000000),
    updated_by TEXT NOT NULL REFERENCES users(id)
);

ALTER TABLE execution_attempts ADD COLUMN pricing_revision INTEGER CHECK(pricing_revision IS NULL OR pricing_revision > 0);
ALTER TABLE execution_attempts ADD COLUMN input_eur_micros_per_million INTEGER CHECK(input_eur_micros_per_million IS NULL OR input_eur_micros_per_million BETWEEN 0 AND 1000000000000);
ALTER TABLE execution_attempts ADD COLUMN cached_input_eur_micros_per_million INTEGER CHECK(cached_input_eur_micros_per_million IS NULL OR cached_input_eur_micros_per_million BETWEEN 0 AND 1000000000000);
ALTER TABLE execution_attempts ADD COLUMN output_eur_micros_per_million INTEGER CHECK(output_eur_micros_per_million IS NULL OR output_eur_micros_per_million BETWEEN 0 AND 1000000000000);
ALTER TABLE execution_attempts ADD COLUMN cost_eur TEXT;

CREATE TRIGGER execution_attempt_pricing_immutable BEFORE UPDATE OF pricing_revision,input_eur_micros_per_million,cached_input_eur_micros_per_million,output_eur_micros_per_million ON execution_attempts
BEGIN SELECT RAISE(ABORT,'immutable_execution_pricing'); END;
CREATE TRIGGER execution_attempt_priced_cost_immutable BEFORE UPDATE OF cost_eur ON execution_attempts
WHEN OLD.measurement='provider_reported'
BEGIN SELECT RAISE(ABORT,'immutable_execution_cost'); END;

PRAGMA user_version=26;
