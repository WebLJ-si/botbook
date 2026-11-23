# S5 — Fork vs rewrite (PARTIAL)
Commands: `git clone --depth 1 https://github.com/milind-soni/OpenMausBot.git /tmp/botbook-openmausbot`; `git rev-parse HEAD`; `du -sh .`; `git ls-files -z ':!:enterprise/**'`; `rg --files server shared electron`; inspect package.json, root LICENSE and LICENSING.md.
Observed: clone succeeded at 3aec210054cdbafec0701100796335f0de1a5b8e, 447 MB, 9,263 non-enterprise tracked paths, 4,591 server/shared/electron paths. TypeScript/Electron application, not a Rust workspace. Root Apache-2.0; enterprise carve-out documented by LICENSING.md. Enterprise contents not inspected/copied.
Verdict: PARTIAL — repository/runtime/license inspection performed; upstream build/test time and test results NOT MEASURED. No install scripts executed.
Decision: rewrite; rationale and consequences in ../decisions/001-rewrite.md.
