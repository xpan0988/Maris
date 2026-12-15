# Contributing to Maris

Thank you for your interest. Maris is Agent Continuity Infrastructure: it keeps work continuous across AI providers, agents, sessions, workspaces and devices, as a vendor-independent governance plane over the native agents. Read [Agent Continuity](docs/concepts/agent-continuity.md) and the [architecture](docs/architecture.md) before proposing a change to how Maris behaves.

## Before you contribute code

Maris's own code does not yet have an open-source license, so code contributions cannot be accepted yet. The contribution terms (a Developer Certificate of Origin or a contributor agreement) will be set when the license is chosen. Until then, issues and discussion are welcome: bug reports, physical test results, documentation corrections and design questions.

## Reporting bugs

Use the bug report template. Maris runs on two devices at once, so include for each device: the Maris (or Pastey) version, the operating system, the agent and its version, and how the devices were connected (same LAN, overlay, or across the internet, direct or relayed as Settings shows). Do not include credentials, session ids, private paths or transcript content. Security issues go through [SECURITY.md](SECURITY.md), not issues.

## Building and testing

```bash
npm install
npm run tauri:dev
```

The full validation stack, the deterministic two-Host tests and the physical acceptance checklists are in [development](docs/development.md). At least run, for a Rust change:

```bash
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo test --manifest-path src-tauri/Cargo.toml
```

and for a frontend change:

```bash
npm run build
npm run test:frontend-integration
```

Some Rust tests bind local ports and open a PTY; a sandboxed shell must allow both.

## Principles a change must keep

These are enforced in code and tests ([architecture invariants](docs/architecture.md#architecture-invariants)):

- The native agent owns HOW. Maris never reimplements an agent, answers its approvals or summarises its work.
- The device that runs work decides, by Accept or the Full Access its user gave. No observation, connection or earlier permission stands in for that.
- Resources move only through reviewed, visible movement; results return exactly and never overwrite a changed source.
- An uncertain outcome is never reported as success, and nothing reruns by itself.

## Documentation

- Label every capability with its status: Released, On main, Built but off, In development, or Long-term vision ([labels](docs/README.md#status-labels)).
- Claim only what tests or physical acceptance have shown, and say which.
- Update the canonical document that owns a topic instead of adding another status narrative; release history goes in the [CHANGELOG](CHANGELOG.md) under `Unreleased`.
- Research and design records are kept as reviewed. A later decision adds a banner; nothing is deleted to hide a superseded design or an open problem.

## Third-party code

Adding, removing or updating a dependency changes what Maris redistributes. Regenerate the notices and commit them with the change:

```bash
node scripts/generate-third-party-notices.mjs
```

`node scripts/generate-third-party-notices.mjs --check` fails when the file is out of date. Code copied from another project keeps its license and copyright notices, as in `src-tauri/crates/` (see `src-tauri/crates/windows-codex-sandbox/UPSTREAM.md`).
