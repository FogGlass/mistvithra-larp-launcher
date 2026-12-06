/** Small formatting helpers shared by the pages. */

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${unit === 0 ? value : value.toFixed(1)} ${units[unit]}`;
}

export function formatVram(mb: number): string {
  if (!mb) return "—";
  if (mb >= 1024) return `${(mb / 1024).toFixed(1)} GB`;
  return `${Math.round(mb)} MB`;
}

export function formatRam(mb: number): string {
  if (!mb) return "—";
  return `${Math.round(mb / 1024)} GB`;
}

export function formatNumber(value: number): string {
  return new Intl.NumberFormat().format(value);
}

export function formatTimestamp(seconds: number): string {
  if (!seconds) return "—";
  const date = new Date(seconds * 1000);
  return new Intl.DateTimeFormat(undefined, {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  }).format(date);
}

export function formatTime(seconds: number): string {
  if (!seconds) return "—";
  return new Intl.DateTimeFormat(undefined, {
    hour: "2-digit",
    minute: "2-digit",
  }).format(new Date(seconds * 1000));
}

/** `1 小时 5 分钟` style distance, rounded up to the next minute. */
export function formatDuration(totalSeconds: number, units: { hour: string; minute: string; second: string }): string {
  const seconds = Math.max(0, Math.round(totalSeconds));
  if (seconds < 60) return `${seconds} ${units.second}`;
  const minutes = Math.floor(seconds / 60);
  const hours = Math.floor(minutes / 60);
  if (hours > 0) {
    const rest = minutes % 60;
    return rest > 0 ? `${hours} ${units.hour} ${rest} ${units.minute}` : `${hours} ${units.hour}`;
  }
  return `${minutes} ${units.minute}`;
}

/** Shortens a long Windows path from the middle so the tail stays readable. */
export function shortenPath(path: string, max = 64): string {
  if (path.length <= max) return path;
  const head = path.slice(0, Math.max(12, Math.floor((max - 3) * 0.45)));
  const tail = path.slice(path.length - Math.floor((max - 3) * 0.55));
  return `${head}…${tail}`;
}

export function basename(path: string): string {
  if (!path) return "";
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts.length ? parts[parts.length - 1] : path;
}
