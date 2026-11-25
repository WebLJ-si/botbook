ALTER TABLE agents ADD COLUMN default_route_selection TEXT NOT NULL DEFAULT 'fixed'
 CHECK(default_route_selection IN ('fixed','least_used','least_busy','cost_aware'));
PRAGMA user_version=29;
