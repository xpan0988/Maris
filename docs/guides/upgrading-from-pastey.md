# Upgrading from Pastey

Maris is Pastey renamed. The first release named Maris is planned as **Maris 2.1**; until it is published, these steps describe its installers, built from main. The upgrade behaviour below follows from how the installers are built and has been checked locally on a Mac; it has not yet been run on physical devices with an installed Pastey ([release gate](../development.md#release-gate-the-rename-from-pastey-to-maris)).

## What carries over

Maris keeps Pastey's bundle identifier (`dev.localfirst.pastey`), so it opens Pastey's data folder with its Bridges, paired devices, Full Access grants and settings as they were. Logs stay in `pastey/logs`, the executable is still `pastey` (`pastey.exe`), and environment variables (`PASTEY_*`) keep their names. Nothing changes on the wire, so pairing with a device still on Pastey 2.0 works exactly as before; some new features need both devices on the new version, and say so.

## Do not run both

Two copies on one data folder interfere. Maris refuses to start while Pastey 2.0.0 or another Maris is using its data, and shows a message. Pastey does not check the other way, so remove Pastey once Maris is installed.

## macOS

The new app is `Maris.app` and does not replace `pastey.app`. Quit Pastey, install Maris, then move `/Applications/pastey.app` to the Trash.

## Windows

- **`.msi`:** the Maris MSI keeps Pastey's upgrade code, so it replaces an MSI-installed Pastey in place.
- **`.exe`:** Maris installs beside Pastey (in `%LOCALAPPDATA%\Maris`). Quit Pastey, install Maris, then uninstall "pastey" from Settings → Apps. In the uninstaller, leave **Delete the application data** unticked: Maris uses the same data, and ticking it deletes your Bridges, pairings and settings. If Pastey started at sign-in from a shortcut in `shell:startup`, replace it with one to Maris.

Do not mix installer kinds: upgrade an `.exe` install with an `.exe`, and an `.msi` install with an `.msi`.

## From 1.x or a 2.0 beta

Install over the existing app with the same kind of installer, and update both devices: earlier versions cannot pair with or reconnect to 2.0.0 or later. A Bridge from an earlier version stays disconnected, with its content kept, until the two devices pair it again from its network panel. Unattended Codex permissions from earlier builds are removed; give Full Access on the controlled device instead.

See the [CHANGELOG](../../CHANGELOG.md) for details.
