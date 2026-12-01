-- 1 only for tasks a signed-in person wrote through the API; everything else stays 0.
ALTER TABLE tasks ADD COLUMN from_person INTEGER NOT NULL DEFAULT 0 CHECK(from_person IN (0,1));
