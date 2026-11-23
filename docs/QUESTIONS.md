# Questions and external prerequisites

- Q1: The separate Slovenian design `docs/nacrt.md` was not supplied. Assumption: the saved implementation guide is the provisional scope; no missing design is fabricated.
- Q2: Docker client exists but its daemon is unavailable. Linux sandbox, container gates and GPU require a Linux/Docker environment. No Docker socket is mounted by default.
- Q3: License has not been chosen. No project license or license headers added; dependency licenses checked separately.
- Q4: Existing Claude status reports API configuration, not a subscription. Isolated profiles must be logged into individually. Existing credentials are never copied. Claude subscription use remains disabled by default.
- Q5: The guide requests real model tests but restricts network calls to registries, GitHub and documentation. Safest reading: no model requests until that conflict is resolved; mock tests remain available.
