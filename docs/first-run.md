# First-run setup

Run `serverctl wizard sl` or `serverctl wizard en` with an absolute DATA_DIR. The wizard collects an organization name, owner username, password and confirmation, then the first driver choice (mock by default). All answers are validated before organization creation. It refuses an existing organization before asking for credentials and acquires the same exclusive lock as the daemon during initialization.

Terminal passwords use hidden input. Piped input accepts five lines in that order, for local provisioning; keep the input and captured output private. Passwords must contain 12–1024 bytes. Organization/user labels are bounded and reject control characters. Invalid, oversized or truncated answers do not create an organization.

The final JSON line deliberately delivers the initial administrator token once to the local caller. Save it securely. The password is never echoed by the wizard. Owner password login can recover access if output delivery is interrupted; optional profile setup failure does not suppress initial token delivery. No setup HTTP endpoint exists.

Mock configures an immediately usable local echo driver. Claude/Codex choices only create isolated metadata/directories and bind the lead agent to that profile. Subscription opt-in remains false, no login process runs and no credentials are imported. The output explicitly reports execution_available=false for those profiles. After setup, the human profile owner uses the [provider onboarding API](ui-integration.md) to consent and log in independently. Real execution requires a supported kernel, the pinned CLI and a confirmed subscription login; the wizard does not establish those prerequisites.

Initialization atomically publishes private organization.json metadata without overwriting an existing file. A process crash before publication can leave an unreferenced organization database; automatic cleanup/recovery of that local bootstrap artifact is not implemented. All files remain under DATA_DIR.

Verification: three Rust wizard tests cover defaults, both isolated CLI choices, repeated setup and invalid input. scripts/smoke-wizard.py executes the real Slovenian command with piped input, verifies one-time token output/reinitialization refusal and checks the audit chain. Interactive terminal masking is implemented with rpassword 7.5.5 but was not tested through an actual terminal session.
