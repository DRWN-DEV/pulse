import type { AppSection } from "../types";

export type PulseChamber = "plan" | "studio" | "social" | "browser" | "darwin";

export interface ChamberMeta {
  id: PulseChamber;
  label: string;
  tagline: string;
  accent: string;
  defaultSection: AppSection;
  sections: AppSection[];
}

export const CHAMBERS: ChamberMeta[] = [
  {
    id: "plan",
    label: "Plan",
    tagline: "Clarify priorities & time-block",
    accent: "#6366F1",
    defaultSection: "today",
    sections: ["today", "inbox", "week", "month", "goals", "filters", "notes", "analytics"],
  },
  {
    id: "studio",
    label: "Studio",
    tagline: "Direct, draft & capture assets",
    accent: "#F59E0B",
    defaultSection: "storyboard",
    sections: ["storyboard", "drafts", "clipboard"],
  },
  {
    id: "social",
    label: "Social",
    tagline: "Isolated multi-account spaces",
    accent: "#F43F5E",
    defaultSection: "social",
    sections: ["social"],
  },
  {
    id: "browser",
    label: "Browser",
    tagline: "Trends Radar & ad-free web",
    accent: "#06B6D4",
    defaultSection: "trends",
    sections: ["trends", "browser"],
  },
  {
    id: "darwin",
    label: "DARWIN",
    tagline: "3D Constellations, AI Core, Flows & MCP",
    accent: "#10B981",
    defaultSection: "darwin",
    sections: ["darwin", "local_ai", "automations", "mcp"],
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
  social: "Social Spaces",
  trends: "Trends Radar",
  browser: "Pulse Browser",
  darwin: "3D Constellations",
  local_ai: "AI Core",
  automations: "Automations",
  mcp: "MCP Protocol",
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
