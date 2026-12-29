export function formatDateISO(d: Date): string {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

export function todayISO(): string {
  return formatDateISO(new Date());
}

export function addDaysISO(base: Date, days: number): string {
  const d = new Date(base);
  d.setDate(d.getDate() + days);
  return formatDateISO(d);
}

export function normalizeDateISO(raw: string | null | undefined): string | null {
  if (!raw) return null;
  const s = raw.trim();
  if (!s) return null;
  const head = s.split(/[T\s]/)[0] || s;
  const parts = head.split(/[-:/.]/).filter(Boolean);
  if (parts.length === 3 && parts[0].length === 4) {
    const y = Number(parts[0]);
    const m = Number(parts[1]);
    const d = Number(parts[2]);
    if (y >= 2000 && y <= 2200 && m >= 1 && m <= 12 && d >= 1 && d <= 31) {
      return `${String(y).padStart(4, "0")}-${String(m).padStart(2, "0")}-${String(d).padStart(2, "0")}`;
    }
  }
  return /^\d{4}-\d{2}-\d{2}$/.test(head) ? head : null;
}

export function formatShortDate(iso: string | null): string {
  if (!iso) return "";
  const clean = normalizeDateISO(iso) ?? iso.slice(0, 10);
  const t = todayISO();
  if (clean === t) return "Today";
  if (clean === addDaysISO(new Date(), 1)) return "Tomorrow";
  if (clean === addDaysISO(new Date(), -1)) return "Yesterday";
  const [y, m, d] = clean.split("-").map(Number);
  if (!y || !m || !d) return iso;
  const dt = new Date(y, m - 1, d);
  const curYear = new Date().getFullYear();
  if (y !== curYear) {
    return dt.toLocaleDateString("en-US", { month: "short", day: "numeric", year: "numeric" });
  }
  return dt.toLocaleDateString("en-US", { month: "short", day: "numeric" });
}

export function formatTimeHHMM(raw: string | null | undefined): string {
  if (!raw) return "";
  const s = raw.trim();
  const m = s.match(/(?:^|T|\s)(\d{1,2}):(\d{2})/);
  if (!m) return s;
  return `${m[1].padStart(2, "0")}:${m[2]}`;
}

export function horizonForDateISO(iso: string | null | undefined): "today" | "week" | "month" {
  if (!iso) return "today";
  const [y, m, d] = iso.slice(0, 10).split("-").map(Number);
  if (!y || !m || !d) return "month";
  const now = new Date();
  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const target = new Date(y, m - 1, d).getTime();
  const diffDays = Math.round((target - startOfToday) / 86400000);
  if (diffDays <= 0) return "today";
  if (diffDays <= 7) return "week";
  return "month";
}

export function isOverdue(dueDate: string | null, status: string): boolean {
  const clean = normalizeDateISO(dueDate);
  if (!clean || status === "done" || status === "archived") return false;
  return clean < todayISO();
}

export function priorityMeta(p: number): { label: string; color: string; bg: string } {
  switch (p) {
    case 3:
      return { label: "P1 High", color: "#F43F5E", bg: "rgba(244,63,94,0.14)" };
    case 2:
      return { label: "P2 Med", color: "#F59E0B", bg: "rgba(245,158,11,0.14)" };
    case 1:
      return { label: "P3 Low", color: "#38BDF8", bg: "rgba(56,189,248,0.14)" };
    default:
      return { label: "None", color: "var(--text-muted)", bg: "var(--bg-hover)" };
  }
}

export function formatDuration(mins: number | null | undefined): string {
  if (!mins || mins <= 0) return "";
  if (mins < 60) return `${mins}m`;
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  return m === 0 ? `${h}h` : `${h}h ${m}m`;
}

export function shiftTimeHHMM(raw: string | null | undefined, deltaMins: number): string {
  const clean = formatTimeHHMM(raw);
  let baseMins = 9 * 60;
  if (clean) {
    const [h, m] = clean.split(":").map(Number);
    if (!Number.isNaN(h) && !Number.isNaN(m)) {
      baseMins = h * 60 + m;
    }
  } else {
    const now = new Date();
    baseMins = now.getHours() * 60 + now.getMinutes();
  }
  const next = Math.max(0, Math.min(23 * 60 + 59, baseMins + deltaMins));
  return `${String(Math.floor(next / 60)).padStart(2, "0")}:${String(next % 60).padStart(2, "0")}`;
}

export function formatRelativeCountdown(
  isoDate: string | null | undefined,
  rawTime: string | null | undefined,
  now: Date = new Date()
): { label: string; tone: "overdue" | "soon" | "today" | "upcoming" } {
  if (!isoDate) return { label: "Unscheduled", tone: "upcoming" };
  const cleanDate = isoDate.slice(0, 10);
  const hhmm = formatTimeHHMM(rawTime);
  const [y, m, d] = cleanDate.split("-").map(Number);
  if (!y || !m || !d) return { label: cleanDate, tone: "upcoming" };

  const today = formatDateISO(now);
  const tomorrow = addDaysISO(now, 1);

  if (hhmm) {
    const [hh, mm] = hhmm.split(":").map(Number);
    const target = new Date(y, m - 1, d, hh || 0, mm || 0, 0);
    const diffMins = Math.round((target.getTime() - now.getTime()) / 60000);
    if (diffMins < 0) {
      const ago = Math.abs(diffMins);
      if (ago < 60) return { label: `${ago}m ago`, tone: "overdue" };
      if (ago < 24 * 60) return { label: `${Math.floor(ago / 60)}h overdue`, tone: "overdue" };
      return { label: `${formatShortDate(cleanDate)} · ${hhmm}`, tone: "overdue" };
    }
    if (diffMins === 0) return { label: "Now!", tone: "soon" };
    if (diffMins < 60) return { label: `in ${diffMins}m`, tone: "soon" };
    if (cleanDate === today) {
      const h = Math.floor(diffMins / 60);
      const rem = diffMins % 60;
      return { label: rem > 0 ? `in ${h}h ${rem}m` : `in ${h}h`, tone: diffMins <= 120 ? "soon" : "today" };
    }
    if (cleanDate === tomorrow) return { label: `Tomorrow · ${hhmm}`, tone: "upcoming" };
    const dt = new Date(y, m - 1, d);
    const diffDays = Math.round(
      (new Date(y, m - 1, d).getTime() -
        new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()) /
        86400000
    );
    if (diffDays > 0 && diffDays <= 6) {
      const wd = dt.toLocaleDateString("en-US", { weekday: "short" });
      return { label: `${wd} · ${hhmm}`, tone: "upcoming" };
    }
    return { label: `${formatShortDate(cleanDate)} · ${hhmm}`, tone: "upcoming" };
  }

  if (cleanDate < today) return { label: `Overdue · ${formatShortDate(cleanDate)}`, tone: "overdue" };
  if (cleanDate === today) return { label: "Today", tone: "today" };
  if (cleanDate === tomorrow) return { label: "Tomorrow", tone: "upcoming" };
  return { label: formatShortDate(cleanDate), tone: "upcoming" };
}

export function taskDateTimeScore(
  isoDate: string | null | undefined,
  rawTime: string | null | undefined
): number {
  if (!isoDate) return Number.MAX_SAFE_INTEGER;
  const [y, m, d] = isoDate.slice(0, 10).split("-").map(Number);
  if (!y || !m || !d) return Number.MAX_SAFE_INTEGER;
  const hhmm = formatTimeHHMM(rawTime);
  if (hhmm) {
    const [hh, mm] = hhmm.split(":").map(Number);
    return new Date(y, m - 1, d, hh || 0, mm || 0, 0).getTime();
  }
  return new Date(y, m - 1, d, 23, 59, 0).getTime();
}
