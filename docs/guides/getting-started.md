# Getting started

This guide installs Maris on two devices, pairs them, and runs a native agent. Each step names its status: **Released** works in the current release (Pastey 2.0.0); **On main** is built but not yet released, and arrives with Maris 2.1.

## Install

Supported platforms: macOS on Apple Silicon and Windows 11 x64. Linux is not supported.

Download from [Releases](https://github.com/xpan0988/Maris/releases/latest). Until Maris 2.1 is released, the latest files are Pastey 2.0.0 (`pastey_2.0.0_*`); from Maris 2.1 they are `maris_<version>_*`.

| Platform | File | Notes |
|---|---|---|
| macOS, Apple Silicon | `*_aarch64.dmg` | There is no Intel build. |
| Windows 11 x64 | `*_x64-setup.exe` | Installs for the current user. This is the installer used in physical testing. |
| Windows 11 x64 | `*_x64_en-US.msi` | Installs for all users. Not used in physical testing. |

Windows installers are unsigned. The current macOS release workflow does not sign or notarize installers. Check the release notes for confirmation of both steps before relying on them.

- **macOS:** verify the release source before opening the disk image. If macOS reports damage, download a fresh copy from Releases.
- **Windows:** SmartScreen may warn about the unknown publisher. Verify the download source before proceeding.

Install the same version on both devices. Devices on an earlier version cannot pair with or reconnect to 2.0.0 or later.

## Install a native agent

Maris uses the agents you already have, with their own sign-ins. Install one on the device that will run it:

- **Codex** (Released): the Codex CLI, or the ChatGPT desktop app with its bundled Codex, signed in. Continuing an existing Codex thread needs a Codex that keeps thread writer locks (0.163.0-alpha.10.2 or later).
- **Claude Code** (On main): the standalone Claude Code CLI, signed in, 2.1.317 or later on macOS and 2.1.319 or later on Windows. If a folder has Claude Code project settings, open it in Claude Code once and accept its trust prompt first.

The device that only starts work on another device needs no agent installed.

## Pair two devices

Pairing creates a **Bridge** between two of your devices. Do it once; afterwards the devices reconnect without a code.

1. On the first device, choose **New Bridge → Create Bridge**. It shows a one-time code.
2. On the second device, on the same network, choose **New Bridge → Join with a code** and type the code.

The code is the password of a SPAKE2 exchange: it cannot be recovered by listening, answers at most 20 guesses and expires after 15 minutes. Pairing grants no permissions by itself.

To pair devices with no network in common (On main), turn on **Settings → General → Connect across the internet** on both, choose **Pair across the internet…** beside the code, and send the ticket it shows together with the code to the other device, which pastes it under Join with a code → "on another network". This has been tested over an emulated carrier, not yet on real networks.

## Run an agent on this device

1. Open **Agents → This device → New conversation**.
2. Choose a folder and an agent, and send a message.

The run uses the agent's own model, tools, permissions and sandbox. Maris never answers the agent's approvals: you answer them in the conversation.

## Run an agent on the other device

1. On the device that will run the agent, open the Bridge, then **Bridge details → Workspaces → Share a folder…**. Turn on **Agent requests** (and **Sessions** to let the other device see the sessions in it).
2. On the other device, open **Agents**, choose the sharing device and that folder, and start a conversation.
3. The sharing device shows the request. Choose **Accept**. The run starts there; its progress, approvals, Stop and reply appear on the device that asked.

Codex on another device is Released; Claude Code on another device is On main. To run without anyone clicking Accept, see [Full Access](across-devices.md#full-access-and-unattended-use-released).

## Next

- [Continue with… and Sources](continue-with.md): continue a session with another agent, here or on another device.
- [Working across devices](across-devices.md): sharing, Full Access, workspace movement, the internet, recovery.
- [Upgrading from Pastey](upgrading-from-pastey.md).
