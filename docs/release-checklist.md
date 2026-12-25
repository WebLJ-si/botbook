# Release checklist

The work loop ends when every box is checked or marked COULD NOT TEST / NOT DONE with a reason.

## Wave 1
- [x] Skills and vaults reach running agents
- [x] Web access for all agents, per-agent switches Real provider run: COULD NOT TEST.
- [x] Prompt-injection protection (mail, webhook, bridge taint; private egress blocked; web log) NetworkPolicy enforcement on k3s: COULD NOT TEST.
- [x] UI audit, fixes, translations, polish

## Wave 2
- [ ] Open audit findings (15 medium, then low)
- [ ] Letta calls and plugins from running agents
- [ ] Open items in docs/PROGRESS.md and docs/implementation-guide.md: implement or mark NOT DONE with the reason
- [ ] Security review of the whole change

## Release
- [ ] License chosen by the owner, LICENSE file, Cargo and image metadata, third-party notices
- [ ] README: what it does, install, update, limits
- [ ] Version bump, tag, GitHub release, Docker image with the version tag, GitHub topics and description
- [ ] docs/FINAL.md: done, not done, could not test, owner actions

## Needs the owner
Real provider sign-ins, TrueNAS host checks, real mail and Telegram accounts.
