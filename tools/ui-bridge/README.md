# ui-bridge

The UI bridge runs Pastey's frontend in a browser against local Host runtimes through Tauri IPC.

- `src-tauri/src/ui_bridge.rs` (an ignored test) starts the pair harness's two Hosts, "Mac" and "Windows". They are paired by code over a real Bridge, and Windows shares a folder with the Mac. Each Host serves the app's own Tauri commands through Tauri's IPC dispatch (`tauri::test`, mock runtime) on localhost: Mac on 17431, Windows on 17432. Codex and Claude Code are the installed ones; the bridge starts no turn by itself. The Mac's Agents reach Source tools through this test binary.
- `vite.config.mjs` serves the frontend on 1430 with a shim that sends `invoke` to the bridge. `?bridge=17431` is the Mac, and `?bridge=17432` is Windows.

```bash
cd src-tauri && cargo build && cargo test --bin pastey ui_bridge::screens_over_a_browser_bridge -- --ignored --nocapture
```

```bash
npx vite --config tools/ui-bridge/vite.config.mjs
```

For Stage L, start the same harness with an isolated three-device Bridge. This mode starts no provider turns.

```bash
PASTEY_TEST_ADD_BRIDGE_DEVICES=1 cargo test --manifest-path src-tauri/Cargo.toml --bin pastey ui_bridge::screens_over_a_browser_bridge -- --ignored --nocapture
```

The Vite query options are `?bridge=17431` for A, `?bridge=17432` for B, and `?bridge=17433` for C. Each Host has its own temporary database.

- The folder dialog returns what `POST http://127.0.0.1:<port>/pick {"path": "..."}` set last.
- Events are not delivered; the screens poll.
- Six commands that need a native window are left out: reveal, logs folder, clipboard and updates.
- Touch `src-tauri/target/ui-bridge/stop` to end the bridge.
- Folders and app data live under `src-tauri/target/ui-bridge/` and a temporary directory. The bridge never touches this Mac's own Pastey data.
