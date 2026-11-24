# Questions and external prerequisites

- Q1: The separate Slovenian design `docs/nacrt.md` was not supplied. Assumption: the saved implementation guide is the provisional scope; no missing design is fabricated.
- Q2 (UPDATED): Docker Desktop was started via `docker desktop start --timeout 30`; engine 29.0.1 / linux aarch64 / LinuxKit 6.12.54 now works. Mock image/runtime checks pass. Required Landlock/bubblewrap probe fails under default seccomp; diagnostic seccomp=unconfined does not fix it. Keep real execution unavailable until a supported sandbox is proven; do not add privileged mode/SYS_ADMIN. TrueNAS and GPU remain untested.
- Q3: License has not been chosen. No project license or license headers added; dependency licenses checked separately.
- Q4: Existing Claude status reports API configuration, not a subscription. Isolated profiles must be logged into individually. Existing credentials are never copied. Claude subscription use remains disabled by default.
- Q5: The guide requests real model tests but restricts network calls to registries, GitHub and documentation. Safest reading: no model requests until that conflict is resolved; mock tests remain available.

- Q2 follow-up (2026-11-24): reading the test VM's /proc/config.gz confirms CONFIG_SECURITY_LANDLOCK is not set. New helper/runner are implemented but this kernel cannot enforce them; do not bypass. Supported Linux requires ABI6+ compiled/enabled. API runtime capability reports this explicitly.
- Q4 follow-up (2026-11-24): image bundles pinned Claude2.1.220/Codex0.146.0; personal profile ownership, consent and browser-driven isolated auth sessions are implemented. Actual account login/model response remains user-dependent and unverified. No global credentials imported.
- Q2 native-host evidence (2026-11-24): Linux CI verifies the enforced kernel probe and Claude version/logged-out startup. Codex still fails version startup with a permission error, including after the narrowly tested anonymous stream-pair fix. Empty-profile diagnostics are being added; no broader permission change or successful real provider execution is claimed.
