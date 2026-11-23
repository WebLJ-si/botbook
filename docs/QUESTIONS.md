# Questions and external prerequisites

- Q1: The separate Slovenian design `docs/nacrt.md` was not supplied. Assumption: the saved implementation guide is the provisional scope; no missing design is fabricated.
- Q2 (UPDATED): Docker Desktop was started via `docker desktop start --timeout 30`; engine 29.0.1 / linux aarch64 / LinuxKit 6.12.54 now works. Mock image/runtime checks pass. Required Landlock/bubblewrap probe fails under default seccomp; diagnostic seccomp=unconfined does not fix it. Keep real execution unavailable until a supported sandbox is proven; do not add privileged mode/SYS_ADMIN. TrueNAS and GPU remain untested.
- Q3: License has not been chosen. No project license or license headers added; dependency licenses checked separately.
- Q4: Existing Claude status reports API configuration, not a subscription. Isolated profiles must be logged into individually. Existing credentials are never copied. Claude subscription use remains disabled by default.
- Q5: The guide requests real model tests but restricts network calls to registries, GitHub and documentation. Safest reading: no model requests until that conflict is resolved; mock tests remain available.
