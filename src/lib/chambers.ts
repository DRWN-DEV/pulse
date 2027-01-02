import type { AppSection, WorkflowRigConfig } from "../types";

export type PulseChamber =
  | "darwin"
  | "plan"
  | "notes"
  | "studio"
  | "editor"
  | "social"
  | "radar"
  | "browser";

export interface ChamberMeta {
  id: PulseChamber;
  label: string;
  tagline: string;
  accent: string;
  defaultSection: AppSection;
  sections: AppSection[];
  /** Always anchored at core (DARWIN) vs modular dockable/lockable workflow node */
  core?: boolean;
}

export const CHAMBERS: ChamberMeta[] = [
  {
    id: "darwin",
    label: "DARWIN",
    tagline: "Beating heart — 3D Constellations, AI Chat, Flows & MCP",
    accent: "#22D3EE",
    defaultSection: "darwin",
    sections: ["darwin", "local_ai", "automations", "mcp", "guide", "rig"],
    core: true,
  },
  {
    id: "plan",
    label: "Plan",
    tagline: "Today, Calendar, Inbox, Goals & Smart Focus",
    accent: "#38BDF8",
    defaultSection: "today",
    sections: ["today", "inbox", "week", "month", "goals", "filters", "analytics"],
  },
  {
    id: "notes",
    label: "Notes",
    tagline: "Scratchpad Knowledge & Clipboard Vault",
    accent: "#A78BFA",
    defaultSection: "notes",
    sections: ["notes", "clipboard"],
  },
  {
    id: "studio",
    label: "Studio",
    tagline: "Storyboards, Visual Beats & Caption Vault",
    accent: "#2DD4BF",
    defaultSection: "storyboard",
    sections: ["storyboard", "drafts"],
  },
  {
    id: "editor",
    label: "Editor",
    tagline: "AI Video Editing Space, Timeline, Motion FX & Style Skills",
    accent: "#F43F5E",
    defaultSection: "editor",
    sections: ["editor"],
  },
  {
    id: "social",
    label: "Social",
    tagline: "Isolated multi-account spaces & Focus Shield",
    accent: "#34D399",
    defaultSection: "social",
    sections: ["social"],
  },
  {
    id: "radar",
    label: "Radar",
    tagline: "Autonomous 13-Source Trends Radar & Velocity Signals",
    accent: "#F59E0B",
    defaultSection: "trends",
    sections: ["trends"],
  },
  {
    id: "browser",
    label: "Browser",
    tagline: "Ad-free Rust WebView2 browser & live web scraper",
    accent: "#06B6D4",
    defaultSection: "browser",
    sections: ["browser"],
  },
];

export const SECTION_LABELS: Record<AppSection, string> = {
  inbox: "Inbox",
  today: "Today",
  week: "This Week",
  month: "This Month",
  goals: "Goals & OKRs",
  filters: "Smart Filters",
  notes: "Scratchpad",
  analytics: "Analytics",
  storyboard: "Storyboard",
  drafts: "Caption Vault",
  clipboard: "Clipboard Vault",
  editor: "AI Video Editor",
  rig: "Workflow Rig",
  social: "Social Spaces",
  trends: "Trends Radar",
  browser: "Pulse Browser",
  darwin: "DARWIN",
  local_ai: "DARWIN",
  automations: "Automations",
  mcp: "MCP Protocol",
  guide: "Pulse Guide & Playbook",
};

export function chamberForSection(section: AppSection): PulseChamber {
  for (const ch of CHAMBERS) {
    if (ch.sections.includes(section)) {
      return ch.id;
    }
  }
  return "plan";
}

export function getChamberMeta(chamber: PulseChamber): ChamberMeta {
  return CHAMBERS.find((c) => c.id === chamber) ?? CHAMBERS[0];
}

/** Return DARWIN core + all currently docked/locked modular workflow nodes in user-configured order. */
export function resolveVisibleChambers(rig: WorkflowRigConfig | null): ChamberMeta[] {
  const darwin = CHAMBERS[0];
  if (!rig || !rig.nodes || rig.nodes.length === 0) {
    return CHAMBERS;
  }
  const orderedActive = [...rig.nodes]
    .filter((n) => n.status === "locked" || n.status === "docked")
    .sort((a, b) => a.order - b.order);
  const out: ChamberMeta[] = [darwin];
  for (const node of orderedActive) {
    const meta = CHAMBERS.find((c) => c.id === node.id);
    if (meta && !meta.core) {
      out.push(meta);
    }
  }
  return out;
}
