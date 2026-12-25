# Execution observations

The server journals each queue claim as a separate execution attempt. A claim can fail a login check, wait for a busy profile or be interrupted before a provider request. Attempt counts are therefore not counts of billable model requests.

Each entry freezes the task, agent, profile and driver identifiers. It contains start/finish timestamps, lifecycle state, measurement source and optional token counts. It does not copy prompts, answers, provider diagnostics, account identities or credentials.

States are `running`, `completed`, `failed`, `deferred` and `interrupted`. Startup marks unfinished attempts interrupted before recovering tasks. Reexecution creates another attempt and preserves earlier entries. Task completion/failure/deferral and attempt finalization share a database transaction, including collaboration replies.

## Observed values and unknowns

- Mock and mechanical work use `measurement: not_applicable`, with null token values.
- CLI and endpoint work start with `measurement: unavailable`. A successful Codex or compatible HTTP result can supply explicitly reported input, cached-input and output counts through the bounded driver decoder. Those become `provider_reported` observations. Claude currently supplies no parsed token observation.
- Observed counts are committed before answer publication. A later publication failure or process interruption does not erase an already recorded observation. Repeating an identical observation is idempotent; changing it conflicts. Terminal attempts cannot be rewritten.
- `quota_percent` remains null because token counts do not establish remaining subscription quota. `cost_eur` is an estimate only when provider-reported tokens and an explicit administrator-configured profile price schedule were both captured; attempts store the immutable rate revision and values used. Rates are decimal EUR per million tokens and estimates round to six decimal places. The estimate is not provider billing truth. Missing observations or schedules stay null and never become zero consumption.

The ledger starts at schema 013. Older completed tasks are not backfilled with invented measurements. A retry can incur additional provider work; this ledger does not change the queue's at-least-once execution semantics or guarantee complete accounting after a crash before a measurement is received.

## API

All routes below require a current general administrator token with admin scope:

| Route | Scope |
| --- | --- |
| `GET /v1/orgs/{org}/profiles/{profile}/usage` | Attempts for the captured profile |
| `GET /v1/orgs/{org}/agents/{agent}/usage` | Attempts for the agent, across profile handoffs |
| `GET /v1/orgs/{org}/profiles/{profile}/pricing` | Current explicit rate schedule and revision; an unconfigured profile returns revision zero and null rates |
| `PUT /v1/orgs/{org}/profiles/{profile}/pricing` | Set rates with `expected_revision`; admin only, audit logged |

Rate fields are decimal strings with at most six fractional digits: `input_eur_per_million`, `cached_input_eur_per_million`, and `output_eur_per_million`. Cached tokens are priced at the cached-input rate instead of the ordinary input rate. A rate change affects only attempts started afterward; earlier attempts retain their rate snapshot and computed estimate.

Responses contain `attempts` in descending sequence order and `next_before`. Supply `?before=<next_before>` for older records. A page contains at most 100 entries; null next_before means there are no older entries in that snapshot. Unsupported query fields and nonpositive cursors are rejected. These are recorded attempts, not lifetime totals, budget enforcement or a completed runtime fallback feature.

## Verification scope

Store/API tests cover interruption/reexecution, profile deferral, preserved observations after failed publication, revisioned pricing, snapshot immutability across rate changes/restart, cost arithmetic, audit rollback, bounded pagination and current authorization. The Codex subprocess fixture verifies that reported counts reach the driver result; the real-process mock smoke verifies per-profile/per-agent API records and durable restart. Prices and token observations are operator-configured/synthetic; no provider billing truth or quota is claimed.

## Provider subscription limits

`GET /v1/orgs/{org}/profiles/{profile}/limits` returns the last reading and `POST` takes a new one. Both are profile-owner only; the POST is audited (`profile.limits_requested`) and shares the CLI concurrency limit. Readings are kept in memory only.

The numbers come from the profile's own CLI inside its pod, without a model request:

- Claude: `claude --print ... /usage`. Percentages are printed only for a full `claude auth login` sign-in. A pasted `setup-token` reports `login_without_limits`.
- Codex: `account/rateLimits/read` on `codex app-server`.

`state` is `ok`, `login_required`, `login_without_limits` or `unavailable`. A missing figure is never shown as zero. The `/usage` text format is not a documented interface, so a CLI upgrade can turn `ok` into `unavailable`.

## Provider sign-in

Claude profiles on the k3s runtime sign in with `claude auth login`: Botbook shows the sign-in URL and passes the returned code to the waiting pod. The resulting `.credentials.json` is refreshed by the CLI and replaces any earlier pasted token (the login pod removes it, even if the dialog was closed). A profile has one sign-in at a time: starting another stops the earlier pod. A submitted code the provider does not accept within 90 seconds ends the sign-in with the CLI's message. When a run reports that the sign-in expired or was revoked, the task fails with `provider_login_required`.

## CLI sandboxes on k3s

Every profile with a Claude or Codex sign-in keeps one pod online (`botbook-warm-<profile>`, requests 100m CPU and 256Mi, limits 2 CPU and 2Gi), so a task does not wait for a pod to start. Tasks hand it a job through the profile's `workspace/.jobs` directory; if the pod does not take the job within 5 seconds, the task uses a one-shot pod as before. Botbook checks the pods every 30 seconds and replaces them after its own restart. It deletes every sandbox pod when it starts and when it shuts down, a warm pod which sees no running Botbook for two minutes ends itself, and the cluster ends any one-shot pod after 11 minutes, so stopping the app is not left waiting for them. A task which exceeds its 180 second limit stops the warm pod.

Unlike a one-shot pod, the warm pod keeps its container between the tasks of one profile. It mounts only that profile's directory, and neither CLI is given a tool that writes files. Set `BOTBOOK_CLI_WARM_PODS=0` to use one-shot pods only. Sign-ins and limit reads always use one-shot pods.

## Desktop CPU and memory

The size chosen for a desktop is its limit. Each desktop reserves only 250m CPU and 512Mi, so idle cores stay available to everything else. A desktop created by an earlier version takes the smaller reservation when it is stopped and started again; its data is kept.

A running desktop shows **Upravljaj**, which opens its screen in a new tab. The server also recreates a missing service at start and every two minutes, so an address lost in an app update returns by itself, possibly on a different port. If it runs without a network address, it shows **Obnovi povezavo** instead: this creates the missing Kubernetes service and does not restart the desktop.

## One port, and a domain in front

Everything, desktops included, can go through Botbook's own port, so a tunnel (for example Cloudflare Tunnel to `http://<host>:9888`) is all that needs forwarding. Opened over HTTPS, **Upravljaj** shows a desktop at `/desktop/<name>/` on the same address, for signed-in administrators only; the cookie it uses is limited to that desktop and ends with the session. Older desktops show **Omogoči prek domene** once, which restarts them. This works on k3s (TrueNAS) only. If the desktop answers `unauthorized`, the same answer carries a `reason` (also logged as `desktop_refused`): `no_cookie` means the browser sent no desktop cookie, `unknown_ticket` that it expired or Botbook restarted, `session_refused` that the sign-in ended or is not an administrator's. In each case, reload Botbook and use **Upravljaj** again. A signed-in visitor can also get `driver_unavailable`: `no_desktop_service` means Botbook found no service for the desktop (it is recreated within two minutes), `desktop_unreachable` that the gateway could not connect to it. After either, click **Upravljaj** again once the desktop shows as running.

On a plain HTTP network address the desktop keeps opening on its own direct port, because it needs HTTPS. Each desktop asks there for its own sign-in (user `botbook`); administrators see the password on the desktop's card, and Botbook signs in by itself when it opens a desktop through its own port. On k3s a desktop created by an earlier version has no password until an administrator uses **Nastavi geslo (ponovni zagon)**, which restarts it; a Docker desktop created earlier gets one only when it is created anew. The sign-in is a single password over a self-signed certificate: do not forward the direct ports to the internet. A desktop gives root access inside its container, so also protect the domain itself (for example with Cloudflare Access) and turn on a second sign-in factor.

## Backup models

A new agent can be given a backup straight away, and every backup has its own profile and model (Claude, Codex, Antigravity or a local model). An agent's world view panel has **Backup models**: an ordered queue of profiles behind the agent's own profile. A backup takes over only when the profile before it cannot be reached (signed out, server not answering, quota used up) and uses the model chosen for it, or that profile's default. Changing the agent's profile keeps the queue.

## Fresh start

**Settings → Fresh start** (owner only) deletes every agent, AI profile including its provider sign-in, department, group room, chat, task, schedule and Telegram, mail and webhook connection. Users and sign-in, desktops, vault and skill definitions (without their assignments), downloaded local models, uploaded artifact files, the audit trail and backups stay. One agent, `lead`, remains on the `default-mock` profile, as after installation. The organization name must be typed, nothing may be running, and a database backup named `backup-before-fresh-start-…` is made first. Sign-ins are files outside the database and cannot be restored from it.

## Weekly backups

The server makes an online backup of the organization database every week (checked hourly, also shortly after a start) and keeps the last 8 automatic ones in the same backups folder as manual ones, which are never removed. Set `BOTBOOK_AUTO_BACKUP=0` to turn this off. A restore also needs the vault key from DATA_DIR.

## World view and the model page

Cards on the world view can be dragged; connections follow and the arrangement is saved in the browser. Departments are drawn as folders; agents without a department stand on the canvas itself. The model page shows CPU use in percent since the previous reading and, per local model, tokens per second of finished runs. The top bar names the working agent and opens its chat. The wheel zooms at the cursor and two fingers zoom on a touch screen. Obsidian vaults appear as cards linked to the agents and departments which may read them.

## Access and usage limits

Owners and administrators can restrict agents and people. Nothing is restricted until a rule is set. Rules are checked when a task is about to start, whichever way it was created.

Per agent and AI account: whether the agent may use the account, a weekly token limit (provider-reported input plus output tokens of the last seven days; unmeasured runs cannot count), and a percent limit. The percent limit compares the fullest window the provider CLI reports for the whole account. The server reads it every 10 minutes for accounts with such a rule; without a reading from the last 30 minutes the account is not used. Readings need the Kubernetes pod runtime: on other hosts a percent limit is refused, and one saved earlier has to be cleared. Only Claude and Codex accounts report a percent; a member's percent limit does not hold back other kinds.

Per member: which agents they may use and a weekly token limit over the tasks they created and the room work their messages led to. Room work follows these rules even though it runs on the account of the agent's owner. Owners and administrators are never restricted.

When a limit is reached the task moves to the next backup account of the agent; without a usable one it waits and is checked again every 5 minutes (at once after a rule changes). A task which no rule allows fails with `access_not_allowed`. Agents created by a lead share its account limits. A removed agent receives no new work, and a task still queued for it fails with `agent_removed`. A task already running is not interrupted, so a limit can be exceeded by the last run.

## Letta memory servers

Owners and administrators can register Letta servers (agent memory, https://docs.letta.com) under **Vaulti & Skilli**: a name, a base URL (https, or http only for localhost, `.local`, single-label and private-network hosts) and an optional API key. The key is stored encrypted, is never returned by any route (the list only says `has_key`) and is never logged. A server is linked to agents and to departments with `read` or `read_write` access. An agent's effective access is its own links plus those of the departments it belongs to; the stronger access wins. Links are replaced per agent or department (`PUT /v1/orgs/{org}/letta/links/{agent|department}/{id}`); `GET /v1/orgs/{org}/letta/effective/{agent}` shows the result. Removing an agent or department, or a server, removes its links. A fresh start keeps the servers and clears the links.

Not built: the calls from a running agent to a Letta server. Only the registry, the links and `effective_letta_servers` in the store exist, so a runner can use them later. COULD NOT TEST against a real Letta server.

## Plugins for Claude Code and Codex

Owners and administrators can register plugins under **Vaulti & Skilli**: a name, a provider (`claude_code` or `codex`), a source, an optional note and an enabled switch. The source is a plain reference: a plugin or marketplace id (`name`, `owner/name`, `name@marketplace`), an `https://` or `ssh://` git address, or `git@host:owner/repo.git`. Whitespace, quotes, shell characters, credentials in the address, query strings, `..` and a leading `-` are refused, and a source is at most 512 bytes. The server only stores the reference: it never downloads, installs or runs a plugin, and any plugin content is untrusted.

A plugin is linked to agents and to departments (`PUT /v1/orgs/{org}/plugins/links/{agent|department}/{id}` with `{"plugin_ids":[...]}` replaces that subject's links). An agent's effective plugins are its own links plus those of the departments it belongs to, only enabled ones, and, when its profile uses Claude Code or Codex, only plugins of that provider (other profile kinds are not filtered). `GET /v1/orgs/{org}/plugins/effective/{agent}` shows the list with name, provider and source; the store function `effective_plugins` returns the same for a runner. Every route needs an administrator and every write is audited. Removing an agent, a department or a plugin removes its links; a fresh start keeps the plugins and clears the links.

Not built: installing the plugins in the provider's command line tool, or passing them to a running agent. That is not automated, and the generated code scripts do not use the list yet. COULD NOT TEST with the real Claude Code or Codex CLI.

## Sessions

A session which is not shared is private: it, its tasks and its summary are open to the person who created it and to owners and administrators. A channel's service user keeps access to the session its channel is bound to. Tasks of collaboration rooms follow room membership. A task created without a session stays visible to every member, as before.

Every message starts a new session, so earlier conversation does not travel with it; choose **Nadaljuj pogovor** to keep going in the open one. Sessions are numbered per agent. Sessions without activity for 30 days are deleted (the three most recent per agent, unfinished ones and channel sessions stay); task records remain without their conversation context. `BOTBOOK_SESSION_RETENTION_DAYS` changes the period and `0` disables it.

## History file and recall

Each agent has a history file (agent panel, **Prenesi zgodovino**), rendered from the task records, so it keeps conversations whose sessions expired. Administrators get everything, others their own. In a task a person wrote, a model which needs an earlier conversation may answer with one line `BOTBOOK_HISTORY: words`; the server then runs it once more with up to five matching exchanges between that agent and that person. Both runs count as usage. Outside input cannot trigger recall.

## Watching an agent work

While a task runs, the chat shows the steps, tools, thinking and the answer as it is written (Claude Code and local models; Codex answers in one piece). It costs no extra tokens. Only the person who may read the task, and administrators, see this content.

## Setup builder and removing agents

Choose **Zgradi setup** in a chat and describe what you want. The agent answers with a plan: departments, agents (profile, model, effort, backups, department, skills, vaults, first message), new skills and vaults, and removals. Nothing changes until an owner or administrator clicks **Izvedi načrt** and confirms; the browser then applies it step by step with that person's rights and reports each step. More than three removals require typing IZBRIŠI. A plan which failed halfway is not run again; ask for a new one.

Removing an agent (agent panel) needs its name typed. Past tasks stay, waiting ones fail, the default agent `lead` and agents with running work cannot be removed.

## Code in a desktop

The **Koda** page, near the top of the menu, keeps a list of projects in this browser: continue the last Claude Code session, choose an older one, or open a project to change it. It takes a project name, a git repository (https or ssh, no password in the address) and a task, a main agent (Claude model and effort) and a team built from entries such as 2× Sonnet and 3× Haiku. **Pripravi skripto** produces a script to paste into a terminal in a virtual desktop. It clones the repository into `~/botbook-projects/<name>`, defines the workers with `claude --agents` and starts the main agent in plan mode: it judges the plan and the team, proposes better ones and waits for approval. Claude Code must be installed in the desktop and you sign in there yourself; Botbook passes no credential and stores nothing on the server (the form is kept in this browser).

Two options sit under the task. **Own branch and folder per agent** (off by default) gives every worker a git worktree in `~/botbook-projects/<name>/work/<agent>` on the branch `botbook/<name>/<agent>`; the main agent works on `botbook/<name>/lead` and merges their reviewed work. **Commit and push regularly** (on by default) adds Claude Code hooks which commit and push every `botbook/<name>/` branch at most every five minutes of work and whenever an agent finishes. The default branch is never pushed, nothing is force pushed, and `.env` files and private keys are left out of automatic commits (other secrets in the folder are not detected, so keep them in `.gitignore`). If a push fails three times, the reason is written to `~/botbook-projects/<name>/GITHUB_DOWN` and the hooks stop Claude; running the script again checks GitHub first and refuses to start while it does not work. The desktop must already be able to push (for example `gh auth login` or an SSH key).

## Design scenes in the chat

**Oblikovanje** under the chat box asks the agent for an animated scene as short JSON (boxes, ellipses, texts, paths and timed keys) instead of code. Botbook checks every value and draws it as an SVG in an HTML file with CSS animation and no script; nothing the agent writes is executed. The answer gets a card: show it, replay it, scrub through time and download the HTML file. The mode stays on, so a follow-up in the continued conversation returns the changed scene. Versions are the chat answers.

The preview shows the scene itself and six screens (two desktop, two tablet, two phone sizes). Drag an element with the mouse, or select it and use the arrow keys (Shift moves further) and the size buttons. On **Prizor** a change applies everywhere, otherwise only to that class of device; the downloaded file picks the class by window width (up to 600 px phone, up to 1100 px tablet). Manual changes are kept in this browser only.

A counter shows the frames this browser draws and the longest frame in the last second. When the preview opens it steps through the animation on every screen and lists elements which end outside the screen, jump, jump again when the loop repeats, cover text, or text under 11 px; a frame rate under 50 while playing is added too. The checks use bounding boxes, so they can miss or over-report, and the screen sizes do not imitate the speed of a real phone or tablet. **Pripravi popravek za agenta** puts the list and the scene, with the manual offsets, into the message box for you to send. Coding projects get no automatic measurement; their brief asks the agents to check the same things at three sizes.

Images and video export are not part of it.

## What an agent treats as a request

A task typed by a signed-in person (chat or new task) reaches the model as that person's request. Session history and the organization charter go with it as background. An administrator's schedule, and work derived only from such tasks, is trusted too. Mail, webhooks, bridges, chat channels, API tasks not marked as a person's and anything of unknown origin are outside content and get no web, vaults, skills or task tools. The server records the origin when the task is created; text inside a message cannot change it.

## Sign-in and errors

A sign-in lasts 30 days. A browser which signed in once with password and passkey together is remembered (the key lives in that browser only); next time the passkey alone is enough there. Removing a passkey, or turning TOTP on or off, makes every remembered browser ask for password and passkey again. A new browser always needs password and passkey first. Adding a passkey asks for your password again, plus a code if TOTP is on.

Once an account has a registered passkey, the password alone no longer signs it in: use the passkey together with the password, or the password with an authenticator or recovery code if TOTP is on. A passkey works only on the address it was registered for, and without TOTP there are no recovery codes, so turn TOTP on as well and keep its recovery codes. Otherwise a lost passkey, or reaching Botbook over another address, leaves no way to sign in.

Warnings and errors are kept in `DATA_DIR/logs/errors.jsonl` (about 2 MB, newest kept; wrong tokens and missing pages are not kept). To collect them for a bug report, run this inside the container and paste the output:

```bash
docker exec <container> serverctl errors        # summary and the last 20 events
docker exec <container> serverctl errors 100    # the last 100 events
```

The lines hold routes, statuses, error kinds, request ids and, for a panic, the file and line. No tokens, passwords or message text.

## Proactive agents

An administrator opens an agent in the world view and uses **Proactivity** in the inspector. The level (off, low, medium, high) sets how often the agent checks (4 hours, 1 hour, 15 minutes) and fills in a default instruction text. Both can be changed, from 10 minutes to 24 hours and up to 8192 bytes of text; your own text is never replaced unless you press **Restore default text**. Turning it on needs a confirmation that the agent may work in the background and use the quota of its connected profile. Results appear in the shared organization room. Changing the agent's profile stops proactivity until it is confirmed again. Turning it off keeps the text.

## Skills and vaults in a run

When a task runs, in chat or in the background, the agent's prompt carries the skills and catalog items assigned to it or to its departments, and excerpts of its assigned Obsidian vaults. Only `.md` and `.txt` files are read, hidden entries and links are skipped, and the newest notes go first. The limits are fixed: 32 KiB of skills, 4 KiB per note and 48 KiB in total, so a large vault reaches the model only in part (file names are listed, up to 200). The excerpts are read-only; a run cannot write to a vault. The text is information for the model, not server instructions. Tasks from outside content get none of it (see below).

## Internet access

Both switches are in the agent's inspector (world view), for owners and administrators, and save at once.

- **Internet access** (web search) is on for every agent until switched off.
- **Read whole pages** is off until switched on for that agent. It has no effect while Internet access is off.

Claude and Codex profiles get the web tools; local endpoint and ACP agents have none. A page is untrusted and can contain misleading instructions. With page reading and a vault, such a page could make the agent send vault data out through a crafted address. The same page reading can reach private network addresses: on k3s Botbook creates a network policy first and falls back to search only if it cannot (its enforcement was not tested); outside k3s only the port is limited to 443. Leave page reading off for agents which handle sensitive material. Searches and opened addresses appear in the task's activity. Outside content (mail, webhooks, bridges, chat channels and anything derived from them) gets no web access at all.

Chat and mail text in the web interface never loads remote images and never turns addresses into links.
