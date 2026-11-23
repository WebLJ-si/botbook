# 003 — Dependency checks without choosing a project license
Context: the owner has not selected a license. cargo-deny initially failed on unlicensed local crates.
Decision: mark workspace crates publish=false and use licenses.private.ignore=true; continue checking third-party dependencies.
Consequences: this does not license the project. Choose a project license before publishing packages.
Reference: https://embarkstudios.github.io/cargo-deny/checks/licenses/cfg.html#private
