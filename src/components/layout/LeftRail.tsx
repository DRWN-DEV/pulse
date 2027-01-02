import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  BarChart3,
  BookOpen,
  Bot,
  Calendar,
  CalendarDays,
  ChevronDown,
  ChevronRight,
  Clapperboard,
  ClipboardList,
  Compass,
  Cpu,
  Dna,
  FilePenLine,
  FileText,
  Film,
  Filter,
  Flame,
  Globe,
  Inbox,
  Keyboard,
  Layers,
  Lock,
  Moon,
  MoonStar,
  PanelLeftClose,
  PanelLeftOpen,
  Pencil,
  Pin,
  Plus,
  Radar,
  RotateCcw,
  Settings,
  Shield,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Star,
  Sun,
  Target,
  VolumeX,
  Workflow,
  X,
  Zap,
} from "lucide-react";
import {
  chamberForSection,
  getChamberMeta,
  resolveVisibleChambers,
  type PulseChamber,
} from "../../lib/chambers";
import { AnimatedThemeToggler } from "../fx";
import { addDaysISO, isOverdue, normalizeDateISO, todayISO } from "../../lib/dates";
import { springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type { AppSection, SocialAccount } from "../../types";

const PLATFORM_BADGES: Record<string, string> = {
  tiktok: "TT",
  x: "X",
  instagram: "IG",
  youtube: "YT",
  facebook: "FB",
  telegram: "TG",
  threads: "@",
  linkedin: "in",
  reddit: "RD",
  discord: "DC",
};

const PLATFORM_NAMES: Record<string, string> = {
  tiktok: "TikTok",
  x: "X / Twitter",
  instagram: "Instagram",
  youtube: "YouTube",
  facebook: "Facebook",
  telegram: "Telegram",
  threads: "Threads",
  linkedin: "LinkedIn",
  reddit: "Reddit",
  discord: "Discord",
};

const CHAMBER_ICONS: Record<PulseChamber, React.ReactNode> = {
  darwin: <Dna className="w-[18px] h-[18px]" />,
  plan: <Compass className="w-[18px] h-[18px]" />,
  notes: <FileText className="w-[18px] h-[18px]" />,
  studio: <Clapperboard className="w-[18px] h-[18px]" />,
  editor: <Film className="w-[18px] h-[18px]" />,
  social: <Globe className="w-[18px] h-[18px]" />,
  radar: <Flame className="w-[18px] h-[18px]" />,
  browser: <Radar className="w-[18px] h-[18px]" />,
};

interface NavEntry {
  id: AppSection;
  label: string;
  icon: React.ReactNode;
  badge?: number | string;
  badgeTone?: "default" | "danger" | "emerald" | "amber";
  kbd?: string;
}

export const LeftRail: React.FC = () => {
  const {
    section,
    setSection,
    activeSocialId,
    selectSocialAccount,
    activeBoardId,
    setActiveBoardId,
    sidebarCollapsed,
    setSidebarCollapsed,
    tasks,
    goals,
    socialAccounts,
    mcpServers,
    builtinMcp,
    localLlmStatus,
    automations,
    automationStatus,
    focusShield,
    clipboardItems,
    storyboards,
    contentDrafts,
    settings,
    updateSettings,
    openAddSocialModal,
    openEditSocialModal,
    setSettingsOpen,
    setShortcutsOpen,
    setTriageDeckOpen,
    setRolloverOpen,
    setAiDrawerOpen,
    sleepSocial,
    sleepAllSocial,
    browserTabs,
    activeBrowserTabId,
    selectBrowserTab,
    createBrowserTab,
    closeBrowserTab,
    browserBookmarks,
    scrapeSnapshots,
    adBlockStats,
    setBrowserCustomizeOpen,
    setBrowserScraperOpen,
    setActiveScrapeSnapshotId,
    openBrowserUrl,
    refreshBrowser,
    pushToast,
    trendDashboard,
    darwinGraph,
    workflowRig,
    editorProjects,
    editorStyleSkills,
    notes,
  } = usePulse();

  const [expandedPlatforms, setExpandedPlatforms] = useState<Record<string, boolean>>({});
  const prevAutoExpandedSocialRef = useRef<string | null>(null);
  const togglePlatformGroup = useCallback((platformKey: string) => {
    setExpandedPlatforms((prev) => ({
      ...prev,
      [platformKey]: !(prev[platformKey] ?? true),
    }));
  }, []);
  const [lastSectionPerChamber, setLastSectionPerChamber] = useState<Record<PulseChamber, AppSection>>({
    darwin: "darwin",
    plan: "today",
    notes: "notes",
    studio: "storyboard",
    editor: "editor",
    social: "social",
    radar: "trends",
    browser: "browser",
  });

  const visibleChambers = useMemo(() => resolveVisibleChambers(workflowRig), [workflowRig]);
  const lockedNodeSet = useMemo(
    () =>
      new Set(
        (workflowRig?.nodes ?? []).filter((n) => n.status === "locked").map((n) => n.id)
      ),
    [workflowRig]
  );
  const hiddenSectionsForNode = useCallback(
    (nodeId: string) =>
      new Set(
        workflowRig?.nodes.find((n) => n.id === nodeId)?.hidden_sections ?? []
      ),
    [workflowRig]
  );

  const activeChamber = chamberForSection(section);
  const chamberMeta = getChamberMeta(activeChamber);

  useEffect(() => {
    setLastSectionPerChamber((prev) =>
      prev[activeChamber] === section ? prev : { ...prev, [activeChamber]: section }
    );
  }, [activeChamber, section]);

  // Group social accounts by platform while preserving sort order
  const socialGroups = useMemo(() => {
    const map = new Map<string, SocialAccount[]>();
    for (const acc of socialAccounts) {
      const key = (acc.platform || "custom").toLowerCase();
      const bucket = map.get(key) ?? [];
      bucket.push(acc);
      map.set(key, bucket);
    }
    return Array.from(map.entries()).map(([platformKey, accounts]) => ({
      platformKey,
      displayName:
        PLATFORM_NAMES[platformKey] ??
        (accounts[0]?.name || platformKey.charAt(0).toUpperCase() + platformKey.slice(1)),
      accounts,
    }));
  }, [socialAccounts]);

  // Auto-expand a multi-account platform group only on initial transition to a new account;
  // never re-open a group that the user explicitly collapsed when socialAccounts refreshes.
  useEffect(() => {
    if (section !== "social" || !activeSocialId) {
      prevAutoExpandedSocialRef.current = null;
      return;
    }
    if (prevAutoExpandedSocialRef.current === activeSocialId) return;
    const active = socialAccounts.find((a) => a.id === activeSocialId);
    if (!active) return;
    prevAutoExpandedSocialRef.current = activeSocialId;
    const key = (active.platform || "custom").toLowerCase();
    const siblings = socialAccounts.filter((a) => (a.platform || "custom").toLowerCase() === key);
    if (siblings.length > 1) {
      setExpandedPlatforms((prev) =>
        prev[key] === undefined ? { ...prev, [key]: true } : prev
      );
    }
  }, [section, activeSocialId, socialAccounts]);

  const today = todayISO();
  const weekDates = useMemo(
    () => new Set(Array.from({ length: 7 }, (_, i) => addDaysISO(new Date(), i))),
    [today]
  );
  const currentMonthPrefix = today.slice(0, 7);

  // Single-pass memoized badge counters (avoids 6x task array rescans per sidebar render)
  const { inboxCount, todayCount, weekCount, monthCount, overdueCount } = useMemo(() => {
    let inbox = 0;
    let todayC = 0;
    let weekC = 0;
    let monthC = 0;
    let overdue = 0;
    for (const t of tasks) {
      if (isOverdue(t.due_date, t.status)) overdue++;
      if (t.status === "done" || t.status === "archived") continue;
      if (t.horizon === "inbox" || t.status === "inbox") inbox++;
      const eff = normalizeDateISO(t.scheduled_date || t.due_date);
      if (t.horizon === "today" || eff === today) todayC++;
      if (t.horizon === "week" || (eff ? weekDates.has(eff) : false) || (!eff && t.horizon === "today")) {
        weekC++;
      }
      if (eff && eff.startsWith(currentMonthPrefix)) monthC++;
    }
    return { inboxCount: inbox, todayCount: todayC, weekCount: weekC, monthCount: monthC, overdueCount: overdue };
  }, [tasks, today, weekDates, currentMonthPrefix]);

  const goalsCount = goals.length;
  const warmSocialAccounts = useMemo(
    () => socialAccounts.filter((a) => a.runtime_state !== "sleeping"),
    [socialAccounts]
  );
  const connectedMcpCount = useMemo(
    () => mcpServers.filter((s) => s.status === "connected").length,
    [mcpServers]
  );
  const enabledAutomationsCount =
    automationStatus?.enabled_automations ?? automations.filter((a) => a.enabled).length;
  const waitingApprovalsCount = automationStatus?.waiting_approvals ?? 0;
  const runningAutomationsCount = automationStatus?.active_runs ?? 0;

  const planHidden = hiddenSectionsForNode("plan");
  const planHorizons: NavEntry[] = (
    [
      { id: "inbox", label: "Inbox", icon: <Inbox className="w-4 h-4" />, badge: inboxCount || undefined, kbd: "1" },
      { id: "today", label: "Today", icon: <Sun className="w-4 h-4" />, badge: todayCount || undefined, kbd: "2" },
      { id: "week", label: "This Week", icon: <CalendarDays className="w-4 h-4" />, badge: weekCount || undefined, kbd: "3" },
      { id: "month", label: "This Month", icon: <Calendar className="w-4 h-4" />, badge: monthCount || undefined, kbd: "4" },
    ] as NavEntry[]
  ).filter((e) => !planHidden.has(e.id));

  const planStrategy: NavEntry[] = (
    [
      { id: "goals", label: "Goals & OKRs", icon: <Target className="w-4 h-4" />, badge: goalsCount || undefined, kbd: "5" },
      {
        id: "filters",
        label: "Smart Filters",
        icon: <Filter className="w-4 h-4" />,
        badge: overdueCount > 0 ? overdueCount : undefined,
        badgeTone: "danger",
      },
      { id: "analytics", label: "Analytics", icon: <BarChart3 className="w-4 h-4" /> },
    ] as NavEntry[]
  ).filter((e) => !planHidden.has(e.id));

  const notesHidden = hiddenSectionsForNode("notes");
  const notesEntries: NavEntry[] = (
    [
      { id: "notes", label: "Scratchpad", icon: <FileText className="w-4 h-4" />, badge: notes.length || undefined },
      { id: "clipboard", label: "Clipboard Vault", icon: <ClipboardList className="w-4 h-4" />, badge: clipboardItems.length || undefined, kbd: "8" },
    ] as NavEntry[]
  ).filter((e) => !notesHidden.has(e.id));

  const studioHidden = hiddenSectionsForNode("studio");
  const studioEntries: NavEntry[] = (
    [
      { id: "storyboard", label: "Storyboard", icon: <Layers className="w-4 h-4" />, badge: storyboards.length || undefined, kbd: "6" },
      { id: "drafts", label: "Caption Vault", icon: <FilePenLine className="w-4 h-4" />, badge: contentDrafts.length || undefined, kbd: "7" },
    ] as NavEntry[]
  ).filter((e) => !studioHidden.has(e.id));

  const darwinEntries: NavEntry[] = [
    {
      id: "darwin",
      label: "DARWIN",
      icon: <Dna className="w-4 h-4" />,
      badge: `G${darwinGraph?.generation ?? 1}`,
      badgeTone: "emerald",
      kbd: "D",
    },
    {
      id: "automations",
      label: "Automations",
      icon: <Workflow className="w-4 h-4" />,
      badge:
        waitingApprovalsCount > 0
          ? `${waitingApprovalsCount}!`
          : runningAutomationsCount > 0
            ? `${runningAutomationsCount}▶`
            : enabledAutomationsCount,
      badgeTone:
        waitingApprovalsCount > 0
          ? "amber"
          : enabledAutomationsCount > 0
            ? "emerald"
            : "default",
      kbd: "W",
    },
    {
      id: "mcp",
      label: "MCP Protocol",
      icon: <Cpu className="w-4 h-4" />,
      badge: connectedMcpCount + (builtinMcp?.running ? 1 : 0),
      badgeTone: builtinMcp?.running ? "emerald" : "default",
      kbd: "M",
    },
  ];

  const handleSelectChamber = (chamber: PulseChamber) => {
    if (chamber === activeChamber) {
      setSidebarCollapsed(!sidebarCollapsed);
      return;
    }
    if (sidebarCollapsed) {
      setSidebarCollapsed(false);
    }
    if (chamber === "social") {
      const targetId = activeSocialId ?? socialAccounts[0]?.id;
      if (targetId) {
        selectSocialAccount(targetId);
      } else {
        setSection("social");
      }
      return;
    }
    const targetSection = lastSectionPerChamber[chamber] ?? getChamberMeta(chamber).defaultSection;
    setSection(targetSection);
  };

  const renderSocialBadge = (acc: SocialAccount, size: "sm" | "md" = "md") => {
    const abbr = PLATFORM_BADGES[acc.platform.toLowerCase()];
    const dim = size === "sm" ? "w-5 h-5 text-[9.5px]" : "w-6 h-6 text-[10px]";
    if (abbr) {
      return (
        <span
          className={`${dim} rounded-lg flex items-center justify-center font-bold shrink-0 text-white`}
          style={{
            backgroundColor: acc.color,
            color: acc.color.toUpperCase() === "#E4E4E7" ? "#09090B" : "#FFFFFF",
          }}
        >
          {abbr}
        </span>
      );
    }
    return (
      <span
        className={`${dim} rounded-lg flex items-center justify-center shrink-0 text-white`}
        style={{ backgroundColor: acc.color || "var(--accent)" }}
      >
        <Globe className="w-3 h-3" />
      </span>
    );
  };

  const renderNavRow = (item: NavEntry) => {
    const active =
      section === item.id || (item.id === "darwin" && section === "local_ai");
    const badgeBg =
      item.badgeTone === "danger"
        ? "rgba(244,63,94,0.18)"
        : item.badgeTone === "amber"
          ? "rgba(245,158,11,0.18)"
          : item.badgeTone === "emerald"
            ? "rgba(16,185,129,0.16)"
            : active
              ? "var(--accent)"
              : "var(--bg-active)";
    const badgeColor =
      item.badgeTone === "danger"
        ? "#FB7185"
        : item.badgeTone === "amber"
          ? "#FBBF24"
          : item.badgeTone === "emerald"
            ? "#34D399"
            : active
              ? "#FFFFFF"
              : "var(--text-secondary)";

    return (
      <motion.button
        key={item.id}
        type="button"
        whileTap={{ scale: 0.985 }}
        onClick={() => setSection(item.id)}
        className="relative w-full flex items-center gap-3 px-3 py-2 rounded-xl text-[13px] font-medium cursor-pointer transition-colors hover:text-[var(--text-primary)]"
        style={{ color: active ? "var(--text-primary)" : "var(--text-secondary)" }}
        title={item.kbd ? `${item.label} (Press ${item.kbd})` : item.label}
      >
        {active && (
          <motion.span
            layoutId="pulse-drawer-active"
            transition={springs.pill}
            className="absolute inset-0 rounded-xl pointer-events-none"
            style={{
              backgroundColor: "var(--accent-soft)",
              boxShadow: "inset 2px 0 0 var(--accent)",
            }}
          />
        )}
        <span
          className="relative z-10 shrink-0"
          style={{ color: active ? "var(--accent-hover)" : "var(--text-muted)" }}
        >
          {item.icon}
        </span>
        <span className="relative z-10 truncate flex-1 text-left">{item.label}</span>
        {item.badge !== undefined && (
          <span
            className="relative z-10 text-[10.5px] font-mono px-1.5 py-0.5 rounded-full shrink-0"
            style={{ backgroundColor: badgeBg, color: badgeColor }}
          >
            {item.badge}
          </span>
        )}
      </motion.button>
    );
  };

  return (
    <aside
      className="shrink-0 flex select-none relative z-10"
      style={{ backgroundColor: "var(--bg-shell)" }}
      aria-label="Primary workspace navigation"
    >
      {/* TIER 1: 68px Living Conduit Mode Dock — DARWIN Beating Heart + Flowing SVG Spine */}
      <div
        className="w-[68px] shrink-0 flex flex-col items-center py-2.5 gap-2 relative border-r"
        style={{ borderColor: "rgba(34, 211, 238, 0.12)" }}
      >
        <nav className="relative flex flex-col items-center gap-2 w-full px-1.5" aria-label="Workspace chambers">
          {/* Continuous Bioluminescent Vertical Fiber-Optic Spine flowing from DARWIN Heart to all docked Nodes */}
          {(() => {
            const activeIdx = Math.max(0, visibleChambers.findIndex((c) => c.id === activeChamber));
            const ys = visibleChambers.map((_, idx) => (idx === 0 ? 27 : 89 + (idx - 1) * 58));
            const activeY = ys[activeIdx] ?? 27;
            const heartY = ys[0] ?? 27;
            const svgH = Math.max(90, (ys[ys.length - 1] ?? 27) + 32);
            return (
              <svg
                width="68"
                height={svgH}
                viewBox={`0 0 68 ${svgH}`}
                className="absolute top-0 left-0 pointer-events-none"
                aria-hidden="true"
              >
                {/* Full-spine subtle holographic trace */}
                <line
                  x1="34"
                  y1={heartY}
                  x2="34"
                  y2={ys[ys.length - 1]}
                  stroke="rgba(34, 211, 238, 0.16)"
                  strokeWidth="1.5"
                />
                {/* Ambient slow energy flow down entire spine */}
                <line
                  x1="34"
                  y1={heartY}
                  x2="34"
                  y2={ys[ys.length - 1]}
                  stroke="rgba(34, 211, 238, 0.35)"
                  strokeWidth="1.5"
                  className="conduit-stream-slow"
                />
                {/* Active glowing fiber-optic path from DARWIN Heart -> Active Chamber -> Stage */}
                {activeIdx === 0 ? (
                  <path
                    d={`M 34 ${heartY} L 68 ${heartY}`}
                    fill="none"
                    stroke="#22D3EE"
                    strokeWidth="2"
                    className="conduit-stream-fast"
                  />
                ) : (
                  <>
                    <path
                      d={`M 34 ${heartY} L 34 ${activeY - 8} Q 34 ${activeY} 42 ${activeY} L 68 ${activeY}`}
                      fill="none"
                      stroke="rgba(34, 211, 238, 0.35)"
                      strokeWidth="2.4"
                    />
                    <path
                      d={`M 34 ${heartY} L 34 ${activeY - 8} Q 34 ${activeY} 42 ${activeY} L 68 ${activeY}`}
                      fill="none"
                      stroke="#22D3EE"
                      strokeWidth="1.8"
                      className="conduit-stream-fast"
                    />
                  </>
                )}
                {/* Glowing terminal junction node kissing the drawer/stage edge */}
                <circle cx="65" cy={activeY} r="2.8" fill="#22D3EE" />
              </svg>
            );
          })()}

          {visibleChambers.map((ch) => {
            const isActive = activeChamber === ch.id;
            const isHeart = ch.id === "darwin";
            const isLocked = lockedNodeSet.has(ch.id);
            const alertDot =
              ch.id === "plan" && overdueCount > 0
                ? "#FB7185"
                : ch.id === "social" && warmSocialAccounts.length > 0
                  ? "#34D399"
                  : ch.id === "radar" && (trendDashboard?.breakout_count ?? 0) > 0
                    ? "#F59E0B"
                    : ch.id === "editor" && editorProjects.length > 0
                      ? "#F43F5E"
                      : ch.id === "browser" &&
                          browserTabs.some((t) => t.url !== "pulse://newtab" && t.runtime_state !== "sleeping")
                        ? "#22D3EE"
                        : ch.id === "darwin" && waitingApprovalsCount > 0
                          ? "#FBBF24"
                          : ch.id === "darwin" && localLlmStatus?.state === "ready"
                            ? "#10B981"
                            : null;

            if (isHeart) {
              return (
                <motion.button
                  key={ch.id}
                  type="button"
                  whileTap={{ scale: 0.94 }}
                  onClick={() => handleSelectChamber(ch.id)}
                  className="relative w-[54px] h-[54px] rounded-2xl flex flex-col items-center justify-center gap-0.5 cursor-pointer transition-all z-10"
                  style={{ color: "#ECFEFF" }}
                  title={`${ch.label} — ${ch.tagline}${isActive ? " (click to fold/expand sidebar)" : ""}`}
                  aria-current={isActive ? "page" : undefined}
                >
                  {/* Twin organic sonar heartbeat rings */}
                  <span
                    className="absolute inset-1 rounded-2xl border border-cyan-400/50 pointer-events-none darwin-heart-ring"
                  />
                  <span
                    className="absolute inset-1 rounded-2xl border border-emerald-400/40 pointer-events-none darwin-heart-ring-delayed"
                  />
                  {/* Beating Heart Core Surface */}
                  <span
                    className="absolute inset-0.5 rounded-2xl pointer-events-none darwin-heart-core"
                    style={{
                      background: isActive
                        ? "linear-gradient(145deg, rgba(34,211,238,0.34), rgba(16,185,129,0.28))"
                        : "linear-gradient(145deg, rgba(8,29,44,0.96), rgba(5,20,31,0.96))",
                      border: isActive
                        ? "1.5px solid rgba(34, 211, 238, 0.8)"
                        : "1px solid rgba(34, 211, 238, 0.45)",
                    }}
                  />
                  <span className="relative z-10 text-cyan-300">
                    {CHAMBER_ICONS[ch.id]}
                    {alertDot && (
                      <span
                        className="absolute -top-0.5 -right-1.5 w-2 h-2 rounded-full ring-2"
                        style={{
                          backgroundColor: alertDot,
                          boxShadow: `0 0 8px ${alertDot}`,
                          ["--tw-ring-color" as string]: "var(--bg-shell)",
                        }}
                      />
                    )}
                  </span>
                  <span className="relative z-10 text-[8.5px] font-bold tracking-[0.12em] text-cyan-200 leading-none">
                    DARWIN
                  </span>
                </motion.button>
              );
            }

            return (
              <motion.button
                key={ch.id}
                type="button"
                whileTap={{ scale: 0.95 }}
                onClick={() => handleSelectChamber(ch.id)}
                className="relative w-[50px] h-[50px] rounded-xl flex flex-col items-center justify-center gap-1 cursor-pointer transition-colors hover:text-[var(--text-primary)] z-10"
                style={{
                  color: isActive ? "var(--text-primary)" : "var(--text-muted)",
                  backgroundColor: isActive ? "transparent" : "rgba(3, 12, 20, 0.88)",
                  border: isActive ? "none" : "1px solid rgba(34, 211, 238, 0.12)",
                }}
                title={`${ch.label} — ${ch.tagline}${isActive ? " (click to fold/expand sidebar)" : ""}`}
                aria-current={isActive ? "page" : undefined}
              >
                {isActive && (
                  <motion.span
                    layoutId="pulse-chamber-active"
                    transition={springs.pill}
                    className="absolute inset-0 rounded-xl pointer-events-none"
                    style={{
                      background:
                        "linear-gradient(145deg, rgba(12, 39, 58, 0.94), rgba(6, 22, 35, 0.96))",
                      boxShadow: `0 0 0 1px ${ch.accent}88, 0 0 18px -4px ${ch.accent}66`,
                    }}
                  />
                )}
                <span
                  className="relative z-10"
                  style={{ color: isActive ? ch.accent : undefined }}
                >
                  {CHAMBER_ICONS[ch.id]}
                  {alertDot && (
                    <span
                      className="absolute -top-0.5 -right-1 w-2 h-2 rounded-full ring-2"
                      style={{
                        backgroundColor: alertDot,
                        boxShadow: `0 0 6px ${alertDot}`,
                        ["--tw-ring-color" as string]: "var(--bg-shell)",
                      }}
                    />
                  )}
                </span>
                <span className="relative z-10 text-[9.5px] font-medium tracking-tight leading-none flex items-center gap-0.5">
                  {ch.label}
                </span>
                {isLocked && (
                  <span
                    className="absolute top-1 right-1 z-20 opacity-75"
                    style={{ color: "#67E8F9" }}
                    title={`${ch.label} is Locked to your Workflow Rig`}
                  >
                    <Lock className="w-2.5 h-2.5" />
                  </span>
                )}
              </motion.button>
            );
          })}

          {/* Customize Modular Workflow Rig & Presets Button */}
          <button
            type="button"
            data-noca-label="Workflow Rig"
            onClick={() => setSection("rig")}
            className="mt-1 w-[46px] h-[30px] rounded-xl border border-dashed flex items-center justify-center gap-1 cursor-pointer transition-all hover:border-cyan-400/60 hover:bg-cyan-500/10"
            style={{
              borderColor: section === "rig" ? "rgba(34,211,238,0.8)" : "rgba(34,211,238,0.28)",
              backgroundColor: section === "rig" ? "rgba(34,211,238,0.16)" : "transparent",
              color: section === "rig" ? "#67E8F9" : "var(--text-muted)",
            }}
            title="Customize Modular Workflow Rig (Dock, Lock, Detach Nodes & Switch Presets)"
            aria-label="Customize Workflow Rig"
          >
            <Workflow className="w-3.5 h-3.5" />
          </button>
        </nav>

        {/* Live Warm Social Quick-Jump Avatars (only shown when active/warm outside Social chamber) */}
        {activeChamber !== "social" && warmSocialAccounts.length > 0 && (
          <>
            <div className="w-6 h-px my-0.5" style={{ backgroundColor: "var(--border-subtle)" }} />
            <div className="flex flex-col items-center gap-1.5">
              {warmSocialAccounts.slice(0, 3).map((acc) => (
                <button
                  key={acc.id}
                  type="button"
                  onClick={() => selectSocialAccount(acc.id)}
                  className="relative p-1 rounded-xl hover:bg-white/10 transition-colors cursor-pointer"
                  title={`Jump to warm ${acc.name}${acc.account_label ? ` (${acc.account_label})` : ""}`}
                >
                  {renderSocialBadge(acc, "sm")}
                  <span
                    className="absolute bottom-0.5 right-0.5 w-2 h-2 rounded-full ring-2"
                    style={{
                      backgroundColor: acc.runtime_state === "active" ? "#10B981" : "#F59E0B",
                      ["--tw-ring-color" as string]: "var(--bg-shell)",
                    }}
                  />
                </button>
              ))}
            </div>
          </>
        )}

        {/* Bottom Anchored Utility Controls */}
        <div className="mt-auto flex flex-col items-center gap-1.5 pb-1">
          <button
            type="button"
            onClick={() => setSidebarCollapsed(!sidebarCollapsed)}
            className="w-9 h-9 rounded-xl flex items-center justify-center hover:bg-white/5 cursor-pointer transition-colors"
            style={{ color: "var(--text-muted)" }}
            title={sidebarCollapsed ? "Expand context panel (Ctrl+\\)" : "Fold into Zen Stage (Ctrl+\\)"}
            aria-label={sidebarCollapsed ? "Expand context panel" : "Collapse context panel"}
          >
            {sidebarCollapsed ? (
              <PanelLeftOpen className="w-4 h-4" />
            ) : (
              <PanelLeftClose className="w-4 h-4" />
            )}
          </button>

          <AnimatedThemeToggler
            theme={settings.theme === "light" ? "light" : "dark"}
            variant="hexagon"
            duration={440}
            onThemeChange={(nextTheme) => void updateSettings({ theme: nextTheme })}
            className="w-9 h-9 rounded-xl flex items-center justify-center hover:bg-white/5 cursor-pointer transition-colors"
            style={{ color: "var(--text-muted)" }}
            title="Switch Dark / Light theme (Hexagonal GPU View Transition)"
            aria-label="Toggle Dark or Light theme"
          />

          <button
            type="button"
            data-noca-label="Pulse Guide and Playbook"
            onClick={() => setSection("guide")}
            className="w-9 h-9 rounded-xl flex items-center justify-center hover:bg-white/5 cursor-pointer transition-colors"
            style={{
              color: section === "guide" ? "#22D3EE" : "var(--text-muted)",
              backgroundColor: section === "guide" ? "rgba(34, 211, 238, 0.14)" : undefined,
            }}
            title="Pulse Guide & DARWIN Prompt Playbook (F1)"
            aria-label="Pulse Guide and Prompt Playbook"
          >
            <BookOpen className="w-4 h-4" />
          </button>

          <button
            type="button"
            onClick={() => setShortcutsOpen(true)}
            className="w-9 h-9 rounded-xl flex items-center justify-center hover:bg-white/5 cursor-pointer transition-colors"
            style={{ color: "var(--text-muted)" }}
            title="Keyboard shortcuts (?)"
            aria-label="Keyboard shortcuts"
          >
            <Keyboard className="w-4 h-4" />
          </button>

          <button
            type="button"
            onClick={() => setSettingsOpen(true)}
            className="w-9 h-9 rounded-xl flex items-center justify-center hover:bg-white/5 cursor-pointer transition-colors"
            style={{ color: "var(--text-muted)" }}
            title="Pulse Settings"
            aria-label="Pulse Settings"
          >
            <Settings className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* TIER 2: Collapsible 228px Contextual Chamber Drawer (Zero 27-Item Soup!) */}
      <AnimatePresence initial={false}>
        {!sidebarCollapsed && (
          <motion.div
            key="chamber-drawer"
            initial={{ width: 0, opacity: 0 }}
            animate={{ width: 228, opacity: 1 }}
            exit={{ width: 0, opacity: 0 }}
            transition={springs.panel}
            className="overflow-hidden shrink-0"
          >
            <div className="w-[228px] h-full flex flex-col px-2.5 pt-2 pb-2">
              {/* Chamber Identity Header */}
              <div className="px-2.5 pt-1 pb-3.5 flex items-start justify-between gap-2">
                <div className="min-w-0">
                  <div className="flex items-center gap-2">
                    <span
                      className="w-2 h-2 rounded-full shrink-0"
                      style={{ backgroundColor: chamberMeta.accent }}
                    />
                    <h2 className="text-[13.5px] font-semibold tracking-tight truncate">
                      {chamberMeta.label}
                    </h2>
                  </div>
                  <p className="text-[11px] mt-0.5 truncate" style={{ color: "var(--text-muted)" }}>
                    {chamberMeta.tagline}
                  </p>
                </div>
              </div>

              {/* Active Chamber Navigation Content */}
              <div className="flex-1 overflow-y-auto overflow-x-hidden space-y-5 pr-0.5">
                {activeChamber === "plan" && (
                  <>
                    <div className="space-y-1">
                      <div
                        className="px-3 pb-1 text-[10px] font-semibold uppercase tracking-wider"
                        style={{ color: "var(--text-muted)" }}
                      >
                        Horizons
                      </div>
                      <nav className="space-y-0.5">{planHorizons.map(renderNavRow)}</nav>
                    </div>

                    <div className="space-y-1">
                      <div
                        className="px-3 pb-1 text-[10px] font-semibold uppercase tracking-wider"
                        style={{ color: "var(--text-muted)" }}
                      >
                        Strategy &amp; Notes
                      </div>
                      <nav className="space-y-0.5">{planStrategy.map(renderNavRow)}</nav>
                    </div>

                    <div
                      className="rounded-2xl border p-2.5 space-y-1.5"
                      style={{
                        backgroundColor: "var(--bg-surface)",
                        borderColor: "var(--border-subtle)",
                      }}
                    >
                      <div
                        className="px-1 text-[10px] font-semibold uppercase tracking-wider flex items-center gap-1.5"
                        style={{ color: "var(--text-muted)" }}
                      >
                        <Sparkles className="w-3 h-3 text-amber-400" />
                        Daily Rituals
                      </div>
                      <button
                        type="button"
                        onClick={() => setTriageDeckOpen(true)}
                        className="w-full flex items-center justify-between px-2.5 py-1.5 rounded-xl text-[12px] font-medium hover:bg-white/5 cursor-pointer transition-colors"
                        style={{ color: "var(--text-secondary)" }}
                      >
                        <span className="flex items-center gap-2">
                          <Zap className="w-3.5 h-3.5 text-cyan-400" />
                          60s Triage Deck
                        </span>
                        <kbd className="font-mono text-[10px] opacity-55">T</kbd>
                      </button>
                      <button
                        type="button"
                        onClick={() => setRolloverOpen(true)}
                        className="w-full flex items-center justify-between px-2.5 py-1.5 rounded-xl text-[12px] font-medium hover:bg-white/5 cursor-pointer transition-colors"
                        style={{ color: "var(--text-secondary)" }}
                      >
                        <span className="flex items-center gap-2">
                          <RotateCcw className="w-3.5 h-3.5 text-indigo-400" />
                          Daily Rollover
                        </span>
                      </button>
                    </div>
                  </>
                )}

                {activeChamber === "notes" && (
                  <div className="space-y-3">
                    <div className="space-y-1">
                      <div
                        className="px-3 pb-1 text-[10px] font-semibold uppercase tracking-wider"
                        style={{ color: "var(--text-muted)" }}
                      >
                        Capture &amp; Knowledge
                      </div>
                      <nav className="space-y-0.5">{notesEntries.map(renderNavRow)}</nav>
                    </div>
                    <div
                      className="mx-1 rounded-xl border p-2.5 text-[11px] space-y-1"
                      style={{
                        backgroundColor: "var(--bg-surface)",
                        borderColor: "var(--border-subtle)",
                        color: "var(--text-muted)",
                      }}
                    >
                      <div className="font-semibold text-[11px]" style={{ color: "var(--text-primary)" }}>
                        DARWIN Synced
                      </div>
                      <div>
                        Every note and pinned clipboard item feeds DARWIN&apos;s hybrid memory &amp; 3D Constellation automatically.
                      </div>
                    </div>
                  </div>
                )}

                {activeChamber === "editor" && (
                  <div className="space-y-3">
                    <div className="space-y-1">
                      <div
                        className="px-3 pb-1 text-[10px] font-semibold uppercase tracking-wider"
                        style={{ color: "var(--text-muted)" }}
                      >
                        Pulse Pro NLE
                      </div>
                      <button
                        type="button"
                        onClick={() => setSection("editor")}
                        className="w-full flex items-center gap-2 px-3 py-2 rounded-xl text-[12px] font-semibold cursor-pointer transition-all"
                        style={{
                          backgroundColor: "rgba(244, 63, 94, 0.16)",
                          color: "#FDA4AF",
                          boxShadow: "inset 2px 0 0 #F43F5E",
                        }}
                      >
                        <Film className="w-4 h-4 shrink-0" />
                        <span className="flex-1 text-left">Premiere AI Suite</span>
                        <span className="text-[10px] font-mono">{editorProjects.length}</span>
                      </button>
                    </div>

                    {/* Sequences */}
                    <div
                      className="mx-1 rounded-xl border p-2.5 text-[11px] space-y-1.5"
                      style={{
                        backgroundColor: "var(--bg-surface)",
                        borderColor: "rgba(34, 211, 238, 0.22)",
                      }}
                    >
                      <div className="flex items-center justify-between text-[10px] font-mono uppercase text-cyan-300">
                        <span>Sequences</span>
                        <span>{editorProjects.length}</span>
                      </div>
                      <div className="space-y-1">
                        {editorProjects.slice(0, 5).map((p) => (
                          <button
                            key={p.id}
                            type="button"
                            onClick={() => setSection("editor")}
                            className="w-full text-left px-2 py-1.5 rounded-lg text-[10.5px] border flex items-center justify-between gap-1 hover:border-cyan-400/45 cursor-pointer"
                            style={{
                              backgroundColor: "var(--bg-canvas)",
                              borderColor: "var(--border-subtle)",
                            }}
                          >
                            <span className="truncate font-medium">{p.name}</span>
                            <span className="text-[9px] font-mono text-slate-400 shrink-0">
                              {p.timeline.aspect_ratio}
                            </span>
                          </button>
                        ))}
                      </div>
                    </div>

                    {/* Style Skills */}
                    <div
                      className="mx-1 rounded-xl border p-2.5 text-[11px] space-y-1.5"
                      style={{
                        backgroundColor: "var(--bg-surface)",
                        borderColor: "rgba(244, 63, 94, 0.25)",
                      }}
                    >
                      <div className="flex items-center justify-between text-[10px] font-mono uppercase text-rose-300">
                        <span>Style Skill Presets</span>
                        <span>{editorStyleSkills.length}</span>
                      </div>
                      {editorStyleSkills.length === 0 ? (
                        <div className="text-[10.5px]" style={{ color: "var(--text-muted)" }}>
                          Drop any reference video in Style Skills to clone its pacing, color &amp; motion DNA.
                        </div>
                      ) : (
                        <div className="space-y-1">
                          {editorStyleSkills.slice(0, 5).map((s) => (
                            <div
                              key={s.id}
                              className="px-2 py-1 rounded-lg text-[10.5px] flex items-center justify-between gap-1 border"
                              style={{
                                backgroundColor: "var(--bg-canvas)",
                                borderColor: "var(--border-subtle)",
                              }}
                            >
                              <span className="truncate">{s.name}</span>
                              <span className="text-[9px] font-mono text-rose-300/80 shrink-0">
                                {s.pacing_profile.cuts_per_min.toFixed(0)}c/m
                              </span>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>

                    {/* Pro NLE Hotkeys Cheat Card */}
                    <div
                      className="mx-1 rounded-xl border p-2.5 text-[10px] font-mono space-y-1"
                      style={{
                        backgroundColor: "var(--bg-surface)",
                        borderColor: "var(--border-subtle)",
                        color: "var(--text-muted)",
                      }}
                    >
                      <div className="text-cyan-300 uppercase text-[9.5px] pb-0.5">Pro NLE Keys</div>
                      <div className="flex justify-between"><span>Play / Shuttle</span><span className="text-slate-200">Space · J K L</span></div>
                      <div className="flex justify-between"><span>Select / Razor</span><span className="text-slate-200">V · C</span></div>
                      <div className="flex justify-between"><span>Split / Ripple Del</span><span className="text-slate-200">^K · ⇧Del</span></div>
                      <div className="flex justify-between"><span>Snap / In-Out</span><span className="text-slate-200">S · I / O</span></div>
                      <div className="flex justify-between"><span>Full Stage Fold</span><span className="text-cyan-300">Ctrl+\</span></div>
                    </div>
                  </div>
                )}

                {activeChamber === "radar" && (
                  <div className="space-y-3">
                    <div className="space-y-1">
                      <div
                        className="px-3 pb-1 text-[10px] font-semibold uppercase tracking-wider"
                        style={{ color: "var(--text-muted)" }}
                      >
                        Autonomous Radar
                      </div>
                      <button
                        type="button"
                        onClick={() => setSection("trends")}
                        className="w-full flex items-center gap-2 px-3 py-2 rounded-xl text-[12px] font-semibold cursor-pointer transition-all"
                        style={{
                          backgroundColor: "rgba(245, 158, 11, 0.16)",
                          color: "#FCD34D",
                          boxShadow: "inset 2px 0 0 #F59E0B",
                        }}
                      >
                        <Flame className="w-4 h-4 shrink-0" />
                        <span className="flex-1 text-left">Trends Radar</span>
                        {(trendDashboard?.breakout_count ?? 0) > 0 && (
                          <span className="text-[9.5px] font-mono px-1.5 py-0.5 rounded-full bg-rose-500/20 text-rose-300">
                            {trendDashboard?.breakout_count}
                          </span>
                        )}
                      </button>
                    </div>
                  </div>
                )}

                {activeChamber === "studio" && (
                  <>
                    <div className="space-y-1">
                      <div
                        className="px-3 pb-1 text-[10px] font-semibold uppercase tracking-wider"
                        style={{ color: "var(--text-muted)" }}
                      >
                        Creative Suite
                      </div>
                      <nav className="space-y-0.5">{studioEntries.map(renderNavRow)}</nav>
                    </div>

                    <div className="space-y-1.5">
                      <div
                        className="px-3 text-[10px] font-semibold uppercase tracking-wider"
                        style={{ color: "var(--text-muted)" }}
                      >
                        Storyboards ({storyboards.length})
                      </div>
                      {storyboards.length === 0 ? (
                        <div
                          className="mx-2 rounded-xl border border-dashed p-3 text-[11px]"
                          style={{ borderColor: "var(--border-subtle)", color: "var(--text-muted)" }}
                        >
                          No storyboards yet. Open Storyboard to direct your first sequence.
                        </div>
                      ) : (
                        <div className="space-y-1">
                          {storyboards.slice(0, 6).map((b) => {
                            const isCurrent = section === "storyboard" && activeBoardId === b.id;
                            return (
                              <button
                                key={b.id}
                                type="button"
                                onClick={() => {
                                  setActiveBoardId(b.id);
                                  setSection("storyboard");
                                }}
                                className="w-full flex items-center justify-between gap-2 px-3 py-2 rounded-xl text-[12px] cursor-pointer transition-colors hover:bg-white/5"
                                style={{
                                  backgroundColor: isCurrent ? "var(--bg-surface)" : "transparent",
                                  color: isCurrent ? "var(--text-primary)" : "var(--text-secondary)",
                                  border: isCurrent
                                    ? "1px solid var(--border-subtle)"
                                    : "1px solid transparent",
                                }}
                              >
                                <span className="truncate font-medium">{b.name}</span>
                                <span className="font-mono text-[10px] opacity-60 shrink-0">
                                  {b.aspect_ratio}
                                </span>
                              </button>
                            );
                          })}
                        </div>
                      )}
                    </div>
                  </>
                )}

                {activeChamber === "social" && (
                  <div className="space-y-3">
                    {focusShield && (
                      <div
                        className="mx-1 rounded-xl border px-3 py-2 flex items-center gap-2 text-[11px]"
                        style={{
                          backgroundColor: "rgba(244,63,94,0.12)",
                          borderColor: "rgba(244,63,94,0.35)",
                          color: "#FB7185",
                        }}
                      >
                        <Shield className="w-3.5 h-3.5 shrink-0" />
                        <span>Focus Shield active — feeds locked</span>
                      </div>
                    )}

                    <div className="px-2 flex items-center justify-between">
                      <span
                        className="text-[10px] font-semibold uppercase tracking-wider"
                        style={{ color: "var(--text-muted)" }}
                      >
                        Accounts ({socialAccounts.length})
                      </span>
                      <div className="flex items-center gap-1">
                        {warmSocialAccounts.length > 0 && (
                          <button
                            type="button"
                            onClick={() => void sleepAllSocial()}
                            className="p-1 rounded-lg hover:bg-white/10 cursor-pointer transition-colors"
                            style={{ color: "var(--text-muted)" }}
                            title={`Hibernate all ${warmSocialAccounts.length} live webview(s)`}
                          >
                            <MoonStar className="w-3.5 h-3.5" />
                          </button>
                        )}
                        <button
                          type="button"
                          onClick={() => openAddSocialModal()}
                          className="p-1 rounded-lg hover:bg-white/10 cursor-pointer transition-colors"
                          style={{ color: "var(--accent-hover)" }}
                          title="Add Social Account or Web App"
                        >
                          <Plus className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </div>

                    <div className="space-y-1">
                      {socialGroups.map((group) => {
                        const primary = group.accounts[0];
                        if (group.accounts.length === 1) {
                          const acc = primary;
                          const isSelected = section === "social" && activeSocialId === acc.id;
                          const statusDot =
                            acc.runtime_state === "active"
                              ? "#10B981"
                              : acc.runtime_state === "background"
                                ? "#F59E0B"
                                : "rgba(148,163,184,0.35)";

                          return (
                            <div key={acc.id} className="group relative flex items-center">
                              <motion.button
                                type="button"
                                whileTap={{ scale: 0.985 }}
                                onClick={() => selectSocialAccount(acc.id)}
                                className="relative w-full flex items-center gap-2.5 px-2.5 py-2 rounded-xl text-[12.5px] font-medium cursor-pointer transition-colors hover:text-[var(--text-primary)] pr-12"
                                style={{
                                  color: isSelected ? "var(--text-primary)" : "var(--text-secondary)",
                                  opacity: focusShield ? 0.55 : 1,
                                }}
                                title={`${acc.name}${acc.account_label ? ` (${acc.account_label})` : ""} · ${acc.runtime_state}`}
                              >
                                {isSelected && (
                                  <motion.span
                                    layoutId="pulse-drawer-active"
                                    transition={springs.pill}
                                    className="absolute inset-0 rounded-xl pointer-events-none"
                                    style={{
                                      backgroundColor: "var(--bg-surface)",
                                      boxShadow: `inset 2px 0 0 ${acc.color === "#E4E4E7" ? "var(--accent)" : acc.color}, 0 0 0 1px var(--border-subtle)`,
                                    }}
                                  />
                                )}
                                <div className="relative z-10 shrink-0">
                                  {renderSocialBadge(acc)}
                                  <span
                                    className="absolute -bottom-0.5 -right-0.5 w-2 h-2 rounded-full ring-2"
                                    style={{
                                      backgroundColor: statusDot,
                                      ["--tw-ring-color" as string]: "var(--bg-shell)",
                                    }}
                                  />
                                </div>
                                <div className="relative z-10 min-w-0 flex-1 text-left">
                                  <div className="truncate leading-tight">{acc.name}</div>
                                  {acc.account_label && (
                                    <div
                                      className="text-[10px] font-mono truncate"
                                      style={{ color: "var(--text-muted)" }}
                                    >
                                      {acc.account_label}
                                    </div>
                                  )}
                                </div>
                                {acc.muted && (
                                  <VolumeX className="relative z-10 w-3 h-3 shrink-0 opacity-50" />
                                )}
                              </motion.button>

                              <div className="opacity-0 group-hover:opacity-100 absolute right-1.5 z-20 flex items-center gap-0.5 transition-opacity">
                                <button
                                  type="button"
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    openAddSocialModal({
                                      platform: acc.platform,
                                      name: group.displayName,
                                      url: acc.url,
                                      icon: acc.icon,
                                      color: acc.color,
                                    });
                                  }}
                                  className="p-1 rounded-lg hover:bg-white/15 cursor-pointer"
                                  style={{ color: "var(--text-muted)" }}
                                  title={`Add another ${group.displayName} account`}
                                >
                                  <Plus className="w-3 h-3" />
                                </button>
                                {acc.runtime_state !== "sleeping" && (
                                  <button
                                    type="button"
                                    onClick={(e) => {
                                      e.stopPropagation();
                                      void sleepSocial(acc.id);
                                    }}
                                    className="p-1 rounded-lg hover:bg-white/15 cursor-pointer"
                                    style={{ color: "var(--text-muted)" }}
                                    title="Hibernate WebView to free RAM"
                                  >
                                    <MoonStar className="w-3 h-3" />
                                  </button>
                                )}
                              </div>
                            </div>
                          );
                        }

                        // Collapsible Multi-Account Platform Group
                        const groupHasSelected =
                          section === "social" && group.accounts.some((a) => a.id === activeSocialId);
                        const isExpanded = expandedPlatforms[group.platformKey] ?? true;
                        const anyActive = group.accounts.some((a) => a.runtime_state === "active");
                        const anyWarm = group.accounts.some((a) => a.runtime_state === "background");
                        const groupDot = anyActive
                          ? "#10B981"
                          : anyWarm
                            ? "#F59E0B"
                            : "rgba(148,163,184,0.35)";

                        return (
                          <div key={group.platformKey} className="space-y-1">
                            <div className="group relative flex items-center">
                              <button
                                type="button"
                                onClick={() => togglePlatformGroup(group.platformKey)}
                                className="w-full flex items-center gap-2.5 px-2.5 py-2 rounded-xl text-[12.5px] font-semibold cursor-pointer transition-colors hover:bg-white/5 pr-12"
                                style={{
                                  color: groupHasSelected
                                    ? "var(--text-primary)"
                                    : "var(--text-secondary)",
                                  opacity: focusShield ? 0.55 : 1,
                                }}
                              >
                                <div className="relative shrink-0">
                                  {renderSocialBadge(primary)}
                                  <span
                                    className="absolute -bottom-0.5 -right-0.5 w-2 h-2 rounded-full ring-2"
                                    style={{
                                      backgroundColor: groupDot,
                                      ["--tw-ring-color" as string]: "var(--bg-shell)",
                                    }}
                                  />
                                </div>
                                <span className="truncate flex-1 text-left">{group.displayName}</span>
                                <span
                                  className="text-[10px] font-mono px-1.5 py-0.5 rounded-full shrink-0"
                                  style={{
                                    backgroundColor: groupHasSelected
                                      ? "var(--accent-soft)"
                                      : "var(--bg-active)",
                                    color: groupHasSelected
                                      ? "var(--accent-hover)"
                                      : "var(--text-muted)",
                                  }}
                                >
                                  {group.accounts.length}
                                </span>
                              </button>

                              <div className="absolute right-1.5 z-20 flex items-center gap-0.5">
                                <button
                                  type="button"
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    openAddSocialModal({
                                      platform: primary.platform,
                                      name: group.displayName,
                                      url: primary.url,
                                      icon: primary.icon,
                                      color: primary.color,
                                    });
                                  }}
                                  className="opacity-0 group-hover:opacity-100 p-1 rounded-lg hover:bg-white/15 cursor-pointer transition-opacity"
                                  style={{ color: "var(--text-muted)" }}
                                  title={`Add another ${group.displayName} account`}
                                >
                                  <Plus className="w-3 h-3" />
                                </button>
                                <button
                                  type="button"
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    togglePlatformGroup(group.platformKey);
                                  }}
                                  className="p-1 rounded-lg hover:bg-white/10 cursor-pointer transition-colors"
                                  style={{ color: "var(--text-muted)" }}
                                  title={isExpanded ? "Collapse accounts" : "Expand accounts"}
                                  aria-label={isExpanded ? "Collapse accounts" : "Expand accounts"}
                                  aria-expanded={isExpanded}
                                >
                                  {isExpanded ? (
                                    <ChevronDown className="w-3.5 h-3.5" />
                                  ) : (
                                    <ChevronRight className="w-3.5 h-3.5" />
                                  )}
                                </button>
                              </div>
                            </div>

                            <AnimatePresence initial={false}>
                              {isExpanded && (
                                <motion.div
                                  key={`group-list-${group.platformKey}`}
                                  initial={{ height: 0, opacity: 0 }}
                                  animate={{ height: "auto", opacity: 1 }}
                                  exit={{ height: 0, opacity: 0 }}
                                  transition={{ duration: 0.16 }}
                                  className="overflow-hidden pl-4 ml-3 border-l space-y-0.5"
                                  style={{ borderColor: "var(--border-subtle)" }}
                                >
                                  {group.accounts.map((acc, idx) => {
                                    const isSelected =
                                      section === "social" && activeSocialId === acc.id;
                                    const statusDot =
                                      acc.runtime_state === "active"
                                        ? "#10B981"
                                        : acc.runtime_state === "background"
                                          ? "#F59E0B"
                                          : "rgba(148,163,184,0.35)";
                                    const subLabel =
                                      acc.account_label || (idx === 0 ? "Main" : `#${idx + 1}`);

                                    return (
                                      <div key={acc.id} className="group/sub relative flex items-center">
                                        <motion.button
                                          type="button"
                                          whileTap={{ scale: 0.985 }}
                                          onClick={() => selectSocialAccount(acc.id)}
                                          className="relative w-full flex items-center gap-2 px-2.5 py-1.5 rounded-xl text-[12px] font-medium cursor-pointer transition-colors hover:text-[var(--text-primary)] pr-10"
                                          style={{
                                            color: isSelected
                                              ? "var(--text-primary)"
                                              : "var(--text-secondary)",
                                            opacity: focusShield ? 0.55 : 1,
                                          }}
                                          title={`${acc.name} (${subLabel}) · ${acc.runtime_state}`}
                                        >
                                          {isSelected && (
                                            <motion.span
                                              layoutId="pulse-drawer-active"
                                              transition={springs.pill}
                                              className="absolute inset-0 rounded-xl pointer-events-none"
                                              style={{
                                                backgroundColor: "var(--bg-surface)",
                                                boxShadow: `inset 2px 0 0 ${acc.color === "#E4E4E7" ? "var(--accent)" : acc.color}`,
                                              }}
                                            />
                                          )}
                                          <span
                                            className="relative z-10 w-2 h-2 rounded-full shrink-0 ring-2"
                                            style={{
                                              backgroundColor: acc.color,
                                              ["--tw-ring-color" as string]: statusDot,
                                            }}
                                          />
                                          <span className="relative z-10 truncate flex-1 text-left">
                                            {acc.name}
                                          </span>
                                          <span
                                            className="relative z-10 text-[9.5px] font-mono px-1 rounded truncate max-w-[60px]"
                                            style={{
                                              backgroundColor: "var(--bg-canvas)",
                                              color: "var(--text-muted)",
                                            }}
                                          >
                                            {subLabel}
                                          </span>
                                        </motion.button>

                                        <div className="opacity-0 group-hover/sub:opacity-100 absolute right-1 z-20 flex items-center gap-0.5 transition-opacity">
                                          <button
                                            type="button"
                                            onClick={(e) => {
                                              e.stopPropagation();
                                              openEditSocialModal(acc);
                                            }}
                                            className="p-0.5 rounded hover:bg-white/15 cursor-pointer"
                                            style={{ color: "var(--text-muted)" }}
                                            title={`Edit ${acc.name}`}
                                          >
                                            <Pencil className="w-2.5 h-2.5" />
                                          </button>
                                          {acc.runtime_state !== "sleeping" && (
                                            <button
                                              type="button"
                                              onClick={(e) => {
                                                e.stopPropagation();
                                                void sleepSocial(acc.id);
                                              }}
                                              className="p-0.5 rounded hover:bg-white/15 cursor-pointer"
                                              style={{ color: "var(--text-muted)" }}
                                              title="Hibernate WebView"
                                            >
                                              <MoonStar className="w-2.5 h-2.5" />
                                            </button>
                                          )}
                                        </div>
                                      </div>
                                    );
                                  })}
                                </motion.div>
                              )}
                            </AnimatePresence>
                          </div>
                        );
                      })}
                    </div>

                    <button
                      type="button"
                      onClick={() => openAddSocialModal()}
                      className="w-full flex items-center justify-center gap-1.5 py-2 rounded-xl border border-dashed text-[11.5px] font-medium cursor-pointer hover:bg-white/5 transition-colors"
                      style={{
                        borderColor: "var(--border-strong)",
                        color: "var(--accent-hover)",
                      }}
                    >
                      <Plus className="w-3.5 h-3.5" />
                      Add Account / App
                    </button>
                  </div>
                )}

                {activeChamber === "browser" && (
                  <div className="space-y-3.5">
                    {/* Primary Switcher: Autonomous Trends Radar + Native Pulse Browser */}
                    <div className="space-y-1">
                      <button
                        type="button"
                        onClick={() => setSection("trends")}
                        className="w-full flex items-center gap-2 px-2.5 py-2 rounded-xl text-[12px] font-semibold cursor-pointer transition-all"
                        style={{
                          backgroundColor: section === "trends" ? "rgba(6, 182, 212, 0.16)" : "var(--bg-canvas)",
                          color: section === "trends" ? "#22D3EE" : "var(--text-secondary)",
                          boxShadow: section === "trends" ? "inset 2px 0 0 #06B6D4" : undefined,
                        }}
                      >
                        <Flame className="w-4 h-4 shrink-0" />
                        <span className="flex-1 text-left truncate">Trends Radar</span>
                        {(trendDashboard?.breakout_count ?? 0) > 0 ? (
                          <span className="text-[9.5px] font-mono px-1.5 py-0.5 rounded-full bg-rose-500/20 text-rose-300">
                            {trendDashboard?.breakout_count} 🔥
                          </span>
                        ) : (
                          <span className="text-[9.5px] font-mono opacity-60">Y</span>
                        )}
                      </button>
                      <button
                        type="button"
                        onClick={() => setSection("browser")}
                        className="w-full flex items-center gap-2 px-2.5 py-2 rounded-xl text-[12px] font-semibold cursor-pointer transition-all"
                        style={{
                          backgroundColor: section === "browser" ? "rgba(6, 182, 212, 0.16)" : "var(--bg-canvas)",
                          color: section === "browser" ? "#22D3EE" : "var(--text-secondary)",
                          boxShadow: section === "browser" ? "inset 2px 0 0 #06B6D4" : undefined,
                        }}
                      >
                        <Globe className="w-4 h-4 shrink-0" />
                        <span className="flex-1 text-left truncate">Pulse Browser</span>
                        <span className="text-[9.5px] font-mono opacity-65">{browserTabs.length}</span>
                      </button>
                    </div>

                    {/* Live Rust Shield Summary Pill */}
                    <div
                      className="p-2.5 rounded-xl border flex items-center justify-between gap-2"
                      style={{
                        backgroundColor: "rgba(6, 182, 212, 0.08)",
                        borderColor: "rgba(6, 182, 212, 0.25)",
                      }}
                    >
                      <div className="flex items-center gap-1.5 min-w-0">
                        <ShieldCheck className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
                        <span className="text-[11px] font-semibold truncate">Rust Shield</span>
                      </div>
                      <span className="text-[10px] font-mono text-emerald-400 shrink-0">
                        {(adBlockStats?.total_blocked ?? 0).toLocaleString()} blocked
                      </span>
                    </div>

                    {/* Vertical Open Tabs (Arc Style) */}
                    <div className="space-y-1">
                      <div className="flex items-center justify-between px-1">
                        <span className="text-[10px] font-semibold uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
                          Tabs ({browserTabs.length})
                        </span>
                        <div className="flex items-center gap-1">
                          <button
                            type="button"
                            onClick={async () => {
                              const count = await api.browserSleepAll();
                              await refreshBrowser();
                              pushToast(`Hibernated ${count} browser tab(s)`, "success");
                            }}
                            className="p-1 rounded hover:bg-white/10 cursor-pointer"
                            style={{ color: "var(--text-muted)" }}
                            title="Hibernate idle browser tabs (Free RAM)"
                          >
                            <MoonStar className="w-3 h-3" />
                          </button>
                          <button
                            type="button"
                            onClick={() => void createBrowserTab("pulse://newtab", "New Tab")}
                            className="p-1 rounded hover:bg-white/10 cursor-pointer text-cyan-400"
                            title="New Browser Tab (Ctrl+T)"
                          >
                            <Plus className="w-3.5 h-3.5" />
                          </button>
                        </div>
                      </div>

                      <div className="space-y-0.5">
                        {browserTabs.map((tab) => {
                          const isSelected = section === "browser" && activeBrowserTabId === tab.id;
                          const isNew = tab.url === "pulse://newtab";
                          return (
                            <div
                              key={tab.id}
                              onClick={() => selectBrowserTab(tab.id)}
                              className="group relative flex items-center gap-2 px-2 py-1.5 rounded-xl cursor-pointer transition-colors"
                              style={{
                                backgroundColor: isSelected ? "var(--bg-surface)" : "transparent",
                                boxShadow: isSelected ? "inset 2px 0 0 #06B6D4" : undefined,
                                color: isSelected ? "var(--text-primary)" : "var(--text-secondary)",
                              }}
                              title={`${tab.title} — ${tab.url}`}
                            >
                              {tab.pinned ? (
                                <Pin className="w-3 h-3 text-cyan-400 shrink-0" />
                              ) : (
                                <span
                                  className="w-2 h-2 rounded-full shrink-0"
                                  style={{
                                    backgroundColor:
                                      tab.runtime_state === "active"
                                        ? "#06B6D4"
                                        : tab.runtime_state === "background"
                                          ? "#10B981"
                                          : "#64748B",
                                  }}
                                />
                              )}
                              <span className="text-[12px] font-medium truncate flex-1">
                                {isNew ? "Startpage" : tab.title || tab.url}
                              </span>
                              {tab.blocked_count > 0 && (
                                <span className="text-[9px] font-mono px-1 rounded bg-emerald-500/15 text-emerald-400 group-hover:hidden">
                                  {tab.blocked_count}
                                </span>
                              )}
                              <div className="hidden group-hover:flex items-center gap-0.5 shrink-0">
                                <button
                                  type="button"
                                  onClick={async (e) => {
                                    e.stopPropagation();
                                    await api.browserTogglePinTab(tab.id);
                                    await refreshBrowser();
                                  }}
                                  className="p-0.5 rounded hover:bg-white/15 cursor-pointer"
                                  title={tab.pinned ? "Unpin tab" : "Pin tab"}
                                >
                                  <Pin className="w-2.5 h-2.5" />
                                </button>
                                <button
                                  type="button"
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    void closeBrowserTab(tab.id);
                                  }}
                                  className="p-0.5 rounded hover:bg-white/15 cursor-pointer"
                                  title="Close tab"
                                >
                                  <X className="w-2.5 h-2.5" />
                                </button>
                              </div>
                            </div>
                          );
                        })}
                      </div>
                    </div>

                    {/* Bookmarks */}
                    {browserBookmarks.length > 0 && (
                      <div className="space-y-1">
                        <div className="px-1 text-[10px] font-semibold uppercase tracking-wider flex items-center gap-1" style={{ color: "var(--text-muted)" }}>
                          <Star className="w-2.5 h-2.5 text-amber-400" />
                          Bookmarks ({browserBookmarks.length})
                        </div>
                        <div className="space-y-0.5 max-h-40 overflow-y-auto">
                          {browserBookmarks.slice(0, 10).map((bm) => (
                            <button
                              key={bm.id}
                              type="button"
                              onClick={() => void openBrowserUrl(bm.url, bm.title)}
                              className="w-full flex items-center gap-2 px-2 py-1 rounded-lg hover:bg-white/5 text-left text-[11.5px] cursor-pointer transition-colors"
                              style={{ color: "var(--text-secondary)" }}
                              title={bm.url}
                            >
                              <span
                                className="w-2 h-2 rounded-full shrink-0"
                                style={{ backgroundColor: bm.favicon_color || "#06B6D4" }}
                              />
                              <span className="truncate flex-1">{bm.title}</span>
                            </button>
                          ))}
                        </div>
                      </div>
                    )}

                    {/* Recent Trend Scrapes */}
                    {scrapeSnapshots.length > 0 && (
                      <div className="space-y-1">
                        <div className="px-1 text-[10px] font-semibold uppercase tracking-wider flex items-center gap-1" style={{ color: "var(--text-muted)" }}>
                          <Radar className="w-2.5 h-2.5 text-cyan-400" />
                          Trend Scrapes ({scrapeSnapshots.length})
                        </div>
                        <div className="space-y-1 max-h-36 overflow-y-auto">
                          {scrapeSnapshots.slice(0, 5).map((snap) => (
                            <button
                              key={snap.id}
                              type="button"
                              onClick={() => {
                                setActiveScrapeSnapshotId(snap.id);
                                setBrowserScraperOpen(true);
                                setSection("browser");
                              }}
                              className="w-full px-2 py-1.5 rounded-lg border text-left hover:border-cyan-500/40 cursor-pointer transition-colors"
                              style={{
                                backgroundColor: "var(--bg-canvas)",
                                borderColor: "var(--border-subtle)",
                              }}
                            >
                              <div className="text-[11px] font-medium truncate">{snap.title}</div>
                              <div className="text-[9.5px] font-mono truncate" style={{ color: "var(--text-muted)" }}>
                                {snap.domain} · {snap.items_count} items
                              </div>
                            </button>
                          ))}
                        </div>
                      </div>
                    )}

                    {/* Customize Browser Footer Button */}
                    <button
                      type="button"
                      onClick={() => setBrowserCustomizeOpen(true)}
                      className="w-full flex items-center justify-center gap-1.5 py-2 rounded-xl border border-dashed text-[11.5px] font-medium cursor-pointer hover:bg-white/5 transition-colors"
                      style={{
                        borderColor: "var(--border-strong)",
                        color: "#22D3EE",
                      }}
                    >
                      <SlidersHorizontal className="w-3.5 h-3.5" />
                      Customize Browser
                    </button>
                  </div>
                )}

                {activeChamber === "darwin" && (
                  <>
                    <div className="space-y-1">
                      <div
                        className="px-3 pb-1 text-[10px] font-semibold uppercase tracking-wider"
                        style={{ color: "var(--text-muted)" }}
                      >
                        DARWIN OS Modules
                      </div>
                      <nav className="space-y-0.5">{darwinEntries.map(renderNavRow)}</nav>
                    </div>

                    {(darwinGraph?.constellations.length ?? 0) > 0 && (
                      <div
                        className="rounded-2xl border p-2.5 space-y-1.5"
                        style={{
                          backgroundColor: "var(--bg-surface)",
                          borderColor: "var(--border-subtle)",
                        }}
                      >
                        <div className="flex items-center justify-between px-1">
                          <span
                            className="text-[10px] font-semibold uppercase tracking-wider"
                            style={{ color: "var(--text-muted)" }}
                          >
                            3D Constellations
                          </span>
                          <span className="text-[10px] font-mono text-emerald-400">
                            {darwinGraph?.nodes.length ?? 0}★
                          </span>
                        </div>
                        <div className="space-y-0.5">
                          {(darwinGraph?.constellations ?? []).slice(0, 5).map((c) => (
                            <button
                              key={c.id}
                              type="button"
                              onClick={() => setSection("darwin")}
                              className="w-full flex items-center gap-2 px-2 py-1 rounded-lg text-[11px] hover:bg-white/5 cursor-pointer transition-colors text-left"
                              style={{ color: "var(--text-secondary)" }}
                            >
                              <span
                                className="w-2 h-2 rounded-full shrink-0"
                                style={{ backgroundColor: c.color, boxShadow: `0 0 7px ${c.color}` }}
                              />
                              <span className="truncate flex-1">{c.name}</span>
                              <span className="font-mono text-[10px] opacity-65">{c.star_count}</span>
                            </button>
                          ))}
                        </div>
                      </div>
                    )}

                    <div
                      className="rounded-2xl border p-3 space-y-2.5 text-[11.5px]"
                      style={{
                        backgroundColor: "var(--bg-surface)",
                        borderColor: "var(--border-subtle)",
                      }}
                    >
                      <div className="flex items-center justify-between">
                        <span
                          className="text-[10px] font-semibold uppercase tracking-wider"
                          style={{ color: "var(--text-muted)" }}
                        >
                          DARWIN Vitals
                        </span>
                        <span
                          className="w-2 h-2 rounded-full"
                          style={{
                            backgroundColor:
                              localLlmStatus?.state === "ready" ? "#10B981" : "#38BDF8",
                          }}
                        />
                      </div>
                      <div className="space-y-1">
                        <div className="flex items-center justify-between gap-2">
                          <span style={{ color: "var(--text-muted)" }}>Evolution</span>
                          <span className="font-mono text-[10.5px] text-emerald-400">
                            GEN {darwinGraph?.generation ?? 1} · {darwinGraph?.total_synapses ?? 0} syn
                          </span>
                        </div>
                        <div className="flex items-center justify-between gap-2">
                          <span style={{ color: "var(--text-muted)" }}>AI Engine</span>
                          <span className="font-mono text-[10.5px] truncate max-w-[110px]">
                            {localLlmStatus?.active_model_name ?? "Cloud / Standby"}
                          </span>
                        </div>
                        <div className="flex items-center justify-between gap-2">
                          <span style={{ color: "var(--text-muted)" }}>MCP Server</span>
                          <span className="font-mono text-[10.5px] text-emerald-400">
                            {builtinMcp?.running ? `:${builtinMcp.port}` : "Off"}
                          </span>
                        </div>
                        <div className="flex items-center justify-between gap-2">
                          <span style={{ color: "var(--text-muted)" }}>Active Flows</span>
                          <span className="font-mono text-[10.5px]">
                            {enabledAutomationsCount}/{automations.length}
                          </span>
                        </div>
                      </div>
                      <button
                        type="button"
                        onClick={() => setAiDrawerOpen(true)}
                        className="w-full flex items-center justify-center gap-1.5 py-1.5 rounded-xl border text-[11px] font-medium cursor-pointer hover:bg-white/5 transition-colors"
                        style={{
                          borderColor: "var(--border-subtle)",
                          color: "var(--accent-hover)",
                        }}
                      >
                        <Bot className="w-3.5 h-3.5" />
                        Open Co-Pilot Drawer
                      </button>
                    </div>
                  </>
                )}
              </div>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </aside>
  );
};
