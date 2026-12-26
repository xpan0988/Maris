import { useEffect, useState } from "react";

// A reset is a time reported by the engine, never confirmation of new credit.
export function quotaReminder(reset: number | string | null | undefined, now: number) {
  const at = typeof reset === "string"
    ? (/^\d{4}-\d{2}-\d{2}T.*(?:Z|[+-]\d{2}:\d{2})$/.test(reset) ? Date.parse(reset) : null)
    : reset;
  if (!at || !Number.isSafeInteger(at) || at < 1_500_000_000_000 || at >= 4_102_444_800_000) {
    return { due: false, at: null, message: "Quota exhausted. The engine did not report a reset time." };
  }
  return at <= now
    ? { due: true, at, message: "The reported reset time has passed. Try continuing this session." }
    : { due: false, at, message: `Quota exhausted. Expected reset · ${new Date(at).toLocaleString()}` };
}

export function watchQuotaReset(at: number, notify: () => void, clock = window, page = document, now = Date.now) {
  let timer: number | undefined;
  let stopped = false;
  function stop() {
    stopped = true;
    clock.clearTimeout(timer);
    clock.removeEventListener("focus", check);
    page.removeEventListener("visibilitychange", check);
  }
  function check() {
    if (stopped) return;
    clock.clearTimeout(timer);
    const delay = at - now();
    if (delay <= 0) {
      stop();
      notify();
    } else {
      timer = clock.setTimeout(check, Math.min(delay, 2_147_483_647));
    }
  }
  clock.addEventListener("focus", check);
  page.addEventListener("visibilitychange", check);
  check();
  return stop;
}

/** Mounted only for the selected session. No background invocation or automatic send. */
export function QuotaReminder({ reset, draft }: {
  reset?: number | string | null;
  draft?: () => void;
}) {
  const [, refresh] = useState(0);
  const { at, due, message } = quotaReminder(reset, Date.now());
  useEffect(() => {
    if (!at || due) return;
    return watchQuotaReset(at, () => refresh(n => n + 1));
  }, [at, due]);
  return <div className="small" role="status" aria-live="polite">
    {message} {due && draft ? <button type="button" className="btn btn-sm" onClick={draft}>Draft “Continue”</button> : null}
  </div>;
}
