# 001 — Implement a new Rust server
Context: S5 inspected OpenMausBot at 3aec210054cdbafec0701100796335f0de1a5b8e.
Observed: 447 MB shallow working tree; 9,263 tracked non-enterprise paths; 4,591 paths in server/shared/electron; package.json specifies TypeScript/Electron, Node >=24, pnpm 10.33.0; no root Cargo.toml.
Decision: new Rust implementation, without copying OpenMausBot or OpenBot code.
Reason: API-only Linux daemon has different runtime and isolation requirements; a fork would retain a large unrelated desktop dependency surface.
Consequences: behavior must be implemented and tested independently; upstream features are not presumed present.
License: inspected root LICENSE and LICENSING.md; Apache-2.0 outside enterprise, separate enterprise terms. No enterprise files read or copied.
Limit: upstream dependency install/build/tests were not run; build time is unknown.
