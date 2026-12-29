const TZ = 'America/Guadeloupe';

export function formatDate(ms?: number | null): string {
  if (!ms) return '';
  return new Intl.DateTimeFormat('en-GB', { timeZone: TZ, day: '2-digit', month: 'short' }).format(new Date(ms));
}

export function formatDateTime(ms?: number | null): string {
  if (!ms) return '';
  return new Intl.DateTimeFormat('en-GB', {
    timeZone: TZ,
    day: '2-digit',
    month: 'short',
    hour: '2-digit',
    minute: '2-digit',
  }).format(new Date(ms));
}

export function formatTime(ms?: number | null): string {
  if (!ms) return '';
  return new Intl.DateTimeFormat('en-GB', { timeZone: TZ, hour: '2-digit', minute: '2-digit' }).format(new Date(ms));
}

export function relativeTime(ms?: number | null): string {
  if (!ms) return '';
  const diff = Date.now() - ms;
  const abs = Math.abs(diff);
  const minute = 60_000;
  const hour = 3_600_000;
  const day = 86_400_000;
  if (abs < minute) return 'just now';
  if (abs < hour) return `${Math.round(abs / minute)}m ${diff > 0 ? 'ago' : 'from now'}`;
  if (abs < day) return `${Math.round(abs / hour)}h ${diff > 0 ? 'ago' : 'from now'}`;
  return `${Math.round(abs / day)}d ${diff > 0 ? 'ago' : 'from now'}`;
}

export function dueLabel(ms?: number | null): string {
  if (!ms) return '';
  const now = Date.now();
  const today = new Date();
  const dayStart = new Date(today.toLocaleString('en-US', { timeZone: TZ }));
  dayStart.setHours(0, 0, 0, 0);
  if (ms < now) return `overdue · ${formatDate(ms)}`;
  if (ms - dayStart.getTime() < 86_400_000) return `today · ${formatTime(ms)}`;
  if (ms - dayStart.getTime() < 2 * 86_400_000) return `tomorrow · ${formatTime(ms)}`;
  return formatDateTime(ms);
}

export function priorityLabel(priority: number): string {
  switch (priority) {
    case 4:
      return 'urgent';
    case 3:
      return 'high';
    case 2:
      return 'medium';
    case 1:
      return 'low';
    default:
      return 'none';
  }
}

export function initials(text: string): string {
  return text
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((word) => word[0]?.toUpperCase() ?? '')
    .join('');
}

export function shortPath(path: string): string {
  if (path.length <= 48) return path;
  return `…${path.slice(path.length - 46)}`;
}
