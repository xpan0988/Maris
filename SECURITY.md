# Security policy

Maris lets one of your devices start agent work on another and lets an agent read sessions from another device, so security reports are taken seriously. The model Maris is meant to enforce is described in the [security model](docs/security-model.md).

## Reporting a vulnerability

Please report vulnerabilities privately through GitHub: on this repository's **Security** tab, choose **Report a vulnerability**. Do not open a public issue, pull request or discussion for a suspected vulnerability.

Include what you can of: the affected version, the platforms of both devices, how they were connected, the steps to reproduce, and what an attacker gains. Leave out real credentials, session content and private paths.

## What is in scope

- Pairing, identity and reconnect: anything that lets a device be taken for another, or pair without the code.
- Authority: anything that runs an agent, opens a terminal, moves a workspace or reads a session without the Accept, Full Access or share permission that should be required, or after it was revoked, burned or expired.
- Sources: reads beyond the attached sessions, the shared folder or the conversation's grant; disclosure of paths.
- Movement and results: a returned result overwriting a changed folder; files written outside the intended folder.
- Recovery: agent work re-run or re-sent without the user asking.
- Transport: decryption, replay or forgery of control messages or transfers.

## Out of scope

- What a native agent does inside its own sandbox and permissions. Report that to the agent's vendor.
- Actions a device can take under Full Access its user deliberately gave.
- Installer signing limitations described in the [installation guide](docs/guides/getting-started.md#install).
- n0's public relays and other third-party services.

## Supported versions

Fixes are made on `main` and ship in the next release. The latest release is Pastey 2.0.0; the next is planned as Maris 2.1.
