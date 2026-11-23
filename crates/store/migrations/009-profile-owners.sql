ALTER TABLE profiles ADD COLUMN owner_user_id TEXT REFERENCES users(id);
ALTER TABLE tasks ADD COLUMN not_before INTEGER NOT NULL DEFAULT 0;
UPDATE profiles SET owner_user_id=COALESCE(
    (SELECT a.actor FROM audit a JOIN users u ON u.id=a.actor WHERE a.action='profile.created' AND a.target=profiles.id ORDER BY a.seq LIMIT 1),
    (SELECT id FROM users WHERE role='owner' ORDER BY id LIMIT 1)
);
CREATE TRIGGER profile_owner_required BEFORE INSERT ON profiles WHEN NEW.owner_user_id IS NULL BEGIN SELECT RAISE(ABORT,'profile_owner_required'); END;
CREATE TRIGGER profile_owner_immutable BEFORE UPDATE OF owner_user_id ON profiles WHEN OLD.owner_user_id IS NOT NEW.owner_user_id BEGIN SELECT RAISE(ABORT,'profile_owner_immutable'); END;
PRAGMA user_version=9;
