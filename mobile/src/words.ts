// Words the screens share.

export function ago(ms?: number): string {
  if (!ms) return "";
  const minutes = Math.round((Date.now() - ms) / 60000);
  if (minutes < 1) return "now";
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.round(minutes / 60);
  return hours < 24 ? `${hours} h` : `${Math.round(hours / 24)} d`;
}

export const statusName: Record<string, string> = {
  quota_exhausted: "Quota exhausted",
  running: "Running",
  idle: "Idle",
  completed: "Done",
  interrupted: "Interrupted",
  failed: "Failed",
  unknown: "",
  queued: "Queued",
  cancelled: "Stopped",
};
