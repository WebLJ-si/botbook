CREATE INDEX agent_bus_requests_completed_recent
ON agent_bus_requests(created_at DESC,id DESC)
WHERE state='completed';

PRAGMA user_version=45;
