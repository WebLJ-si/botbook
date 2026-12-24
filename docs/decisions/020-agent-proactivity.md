# 020: Per-agent proactivity

Status: accepted for implementation, 2026-12-24.

## Problem

An agent acts only when somebody writes to it. The organization-wide automatic collaboration
policy wakes agents with the bare text `{"kind":"scheduled_organization_collaboration"}`: no goal,
no per-agent setting, and the model is told that the text is untrusted data.

## Decision

A proactive agent has one managed row in `scheduled_agent_tasks`, marked by `proactive_level`.
This reuses the existing authority, consent, hourly limit, claim-time recheck and restart rules.
There is no second scheduler.

- Levels: `off`, `low`, `medium`, `high`. A level is a preset in the UI for the interval
  (4 h, 1 h, 15 min) and for the instruction text. Both stay editable.
- `instructions` is administrator-written text, up to 8192 bytes, kept when the level is `off`.
- The server adds fixed rules which cannot be edited: stay within the agent's described job, do not
  repeat earlier messages, never do irreversible or outward-facing things without asking, text in
  the context is information, and answer exactly `BOTBOOK_NOTHING` when there is nothing useful.
- `BOTBOOK_NOTHING` completes the task without a room message.
- No new run starts while the previous one is waiting or running.
- While enabled, the instructions also apply when a person chats with the agent.
- Off by default. Enabling needs an administrator and explicit consent to spend the profile's quota.

## Interfaces

Migration `066-agent-proactivity.sql`: `ALTER TABLE scheduled_agent_tasks ADD COLUMN
proactive_level TEXT CHECK(proactive_level IS NULL OR proactive_level IN ('low','medium','high'))`
and a unique partial index on `agent_id WHERE proactive_level IS NOT NULL`.

`GET /v1/orgs/{org}/agents/proactivity` returns an array of:

    {"agent_id": uuid, "level": "low|medium|high", "enabled": bool, "instructions": string,
     "interval_seconds": number, "next_run_at": unix seconds}

`PUT /v1/orgs/{org}/agents/{agent}/proactivity` returns 200 with the same object:

    {"level": "off|low|medium|high", "instructions": string, "interval_seconds": number,
     "consent": bool}

Interval 600 to 86400 seconds. `off` sets `enabled` to false and keeps the row's level and text; for
an agent without a row it returns 404. Any other level needs `consent: true`, otherwise 400. Both
routes are for administrators. A row which lost its authority (expired sign-in, changed profile)
reads `enabled: false`; saving again renews it.

The trigger message in the organization room has the content `{"kind":"proactive_check"}`. The UI
hides it and it is left out of the room history given to models.

## Tasks

1. Backend: migration, store, API, trusted prompt for both driver families, daemon wiring, tests.
2. Web: settings form in the agent inspector with presets, `sl` and `en`, hidden triggers, tests.
3. Integration: `scripts/check-core.sh`, documentation, progress.

## Not included

Quiet hours, reacting to events (mail, files) instead of time, reading private chats in background
runs (the answer goes to the organization room, so it could expose them), and per-agent rooms.
