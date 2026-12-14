import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

/** What the phone's Rust core reports about itself (`companion_core_status`). */
type CoreStatus = {
  protocol: string;
  platform: string;
  sessionKeyFingerprint: string;
  selfCheck: string;
};

/**
 * Phase 0 shell: proves the Tauri iOS app starts, renders this UI entry and
 * reaches the shared Rust protocol core. The Companion's screens (Needs you,
 * Hosts, conversations, sharing) replace it once the link exists.
 */
export function App() {
  const [status, setStatus] = useState<CoreStatus | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    invoke<CoreStatus>("companion_core_status")
      .then(setStatus)
      .catch((reason) => setError(String(reason)));
  }, []);

  return (
    <main style={{ fontFamily: "-apple-system, system-ui, sans-serif", padding: "calc(env(safe-area-inset-top) + 24px) 20px 24px" }}>
      <h1 style={{ fontSize: 28, margin: "0 0 8px" }}>Maris</h1>
      <p style={{ color: "#666", margin: "0 0 24px" }}>Companion · not paired with a computer yet</p>
      {error && <p role="alert" style={{ color: "#b00020" }}>Core unavailable: {error}</p>}
      {status && (
        <dl id="core-status" style={{ display: "grid", gridTemplateColumns: "auto 1fr", gap: "6px 12px", fontSize: 15 }}>
          <dt>Protocol</dt>
          <dd style={{ margin: 0 }}>{status.protocol}</dd>
          <dt>Platform</dt>
          <dd style={{ margin: 0 }}>{status.platform}</dd>
          <dt>Session key</dt>
          <dd style={{ margin: 0 }}>{status.sessionKeyFingerprint}</dd>
          <dt>Self-check</dt>
          <dd style={{ margin: 0 }}>{status.selfCheck}</dd>
        </dl>
      )}
    </main>
  );
}
