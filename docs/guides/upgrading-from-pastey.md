# Upgrading from Pastey

Maris 2.1 is the first supported version. Install it or a later version on every device. Migration from earlier versions and connections to devices running Pastey are unsupported.

## Protect existing data

Maris still uses the identifier `dev.localfirst.pastey` and can open the same data folder. Quit Pastey and back up that folder before starting Maris. Review any existing Bridges and Full Access grants before use. The installer behavior below explains how to avoid accidental data loss.

## Do not run both

Two copies on one data folder interfere. Maris refuses to start while Pastey 2.0.0 or another Maris is using its data, and shows a message. Pastey does not check the other way, so remove Pastey once Maris is installed.

## macOS

The new app is `Maris.app` and does not replace `pastey.app`. Quit Pastey, install Maris, then move `/Applications/pastey.app` to the Trash.

## Windows

- **`.msi`:** the Maris MSI keeps Pastey's upgrade code, so it replaces an MSI-installed Pastey in place.
- **`.exe`:** Maris installs beside Pastey (in `%LOCALAPPDATA%\Maris`). Quit Pastey, install Maris, then uninstall "pastey" from Settings → Apps. In the uninstaller, leave **Delete the application data** unticked: Maris uses the same data, and ticking it deletes your Bridges, pairings and settings. If Pastey started at sign-in from a shortcut in `shell:startup`, replace it with one to Maris.

Do not mix installer kinds: upgrade an `.exe` install with an `.exe`, and an `.msi` install with an `.msi`.
