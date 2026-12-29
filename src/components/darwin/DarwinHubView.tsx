import React, { Suspense, lazy, useEffect, useMemo } from "react";
import { motion } from "motion/react";
import { Bot, Cpu, Dna, Sparkles, Workflow } from "lucide-react";
import { springs } from "../../lib/motion";
import { usePulse } from "../../store/PulseContext";
import type { AppSection } from "../../types";
import { DarwinBrainView } from "./DarwinBrainView";

const AutomationsView = lazy(() =>
  import("../automations/AutomationsView").then((m) => ({ default: m.AutomationsView }))
);
const McpHubView = lazy(() =>
  import("../mcp/McpHubView").then((m) => ({ default: m.McpHubView }))
);

type DarwinLens = "darwin" | "automations" | "mcp";

const LensFallback: React.FC = () => (
  <div className="h-full w-full flex items-center justify-center" style={{ backgroundColor: "#040710" }}>
    <div
      className="w-5 h-5 rounded-full border-2 border-t-transparent animate-spin"
      style={{ borderColor: "#10B981", borderTopColor: "transparent" }}
    />
  </div>
);

export const DarwinHubView: React.FC = () => {
  const {
    section,
    setSection,
    darwinGraph,
    refreshDarwin,
    automations,
    automationStatus,
    mcpServers,
    builtinMcp,
    setAiDrawerOpen,
  } = usePulse();

  useEffect(() => {
    if (!darwinGraph) {
      void refreshDarwin();
    }
  }, [darwinGraph, refreshDarwin]);

  // Both "darwin" and legacy "local_ai" route to the ONE unified DARWIN 3D + AI stage
  const activeLens: DarwinLens =
    section === "automations" || section === "mcp" ? section : "darwin";

  const enabledFlows = useMemo(() => automations.filter((a) => a.enabled).length, [automations]);
  const waitingApprovals = automationStatus?.waiting_approvals ?? 0;
  const connectedMcp = useMemo(
    () => mcpServers.filter((s) => s.status === "connected").length,
    [mcpServers]
  );

  const lenses: Array<{
    id: DarwinLens;
    label: string;
    icon: React.ReactNode;
    kbd: string;
    badge?: string;
    badgeTone?: "emerald" | "amber" | "muted";
  }> = [
    {
      id: "darwin",
      label: "DARWIN",
      icon: <Sparkles className="w-3.5 h-3.5" />,
      kbd: "D",
      badge: `${darwinGraph?.nodes.length ?? 0}★`,
      badgeTone: "emerald",
    },
    {
      id: "automations",
      label: "Automations",
      icon: <Workflow className="w-3.5 h-3.5" />,
      kbd: "W",
      badge: waitingApprovals > 0 ? `${waitingApprovals}!` : `${enabledFlows}`,
      badgeTone: waitingApprovals > 0 ? "amber" : enabledFlows > 0 ? "emerald" : "muted",
    },
    {
      id: "mcp",
      label: "MCP Protocol",
      icon: <Cpu className="w-3.5 h-3.5" />,
      kbd: "M",
      badge: builtinMcp?.running ? `:${builtinMcp.port}` : `${connectedMcp}`,
      badgeTone: builtinMcp?.running ? "emerald" : "muted",
    },
  ];

  const badgeStyle = (tone: "emerald" | "amber" | "muted" | undefined) => {
    if (tone === "amber") {
      return { backgroundColor: "rgba(245, 158, 11, 0.2)", color: "#FBBF24" };
    }
    if (tone === "emerald") {
      return { backgroundColor: "rgba(16, 185, 129, 0.16)", color: "#34D399" };
    }
    return { backgroundColor: "rgba(148, 163, 184, 0.14)", color: "#94A3B8" };
  };

  return (
    <div className="h-full w-full flex flex-col overflow-hidden" style={{ backgroundColor: "#040710" }}>
      {/* MINIMALIST UNIFIED DARWIN COMMAND RIBBON */}
      <header
        className="h-[46px] px-3.5 border-b flex items-center justify-between gap-3 shrink-0 z-30 relative"
        style={{
          background: "linear-gradient(90deg, rgba(6,10,22,0.98) 0%, rgba(7,14,26,0.96) 50%, rgba(6,10,22,0.98) 100%)",
          borderColor: "rgba(52, 211, 153, 0.16)",
        }}
      >
        <div
          className="absolute bottom-0 left-0 right-0 h-[1px] pointer-events-none"
          style={{
            background:
              "linear-gradient(90deg, transparent 0%, rgba(16,185,129,0.45) 30%, rgba(34,211,238,0.5) 55%, transparent 100%)",
          }}
        />

        {/* LEFT: DARWIN CREST */}
        <div className="flex items-center gap-2 min-w-0 shrink-0">
          <div
            className="w-7 h-7 rounded-xl flex items-center justify-center shrink-0 relative"
            style={{
              background: "linear-gradient(135deg, rgba(16,185,129,0.22), rgba(6,182,212,0.22))",
              border: "1px solid rgba(52,211,153,0.44)",
              color: "#34D399",
              boxShadow: "0 0 16px rgba(16, 185, 129, 0.2)",
            }}
          >
            <Dna className="w-3.5 h-3.5" />
          </div>
          <span className="text-[13px] font-bold tracking-[0.14em] text-slate-100">DARWIN</span>
          <span className="px-1.5 py-0.5 rounded-full text-[9.5px] font-mono font-bold bg-emerald-500/15 text-emerald-300 border border-emerald-500/30">
            GEN {darwinGraph?.generation ?? 1}
          </span>
        </div>

        {/* CENTER: CLEAN 3-LENS SWITCHER */}
        <nav
          className="flex items-center gap-1 p-1 rounded-2xl border"
          style={{
            backgroundColor: "rgba(3, 6, 15, 0.85)",
            borderColor: "rgba(148, 163, 184, 0.15)",
          }}
          aria-label="DARWIN workspace modules"
        >
          {lenses.map((lens) => {
            const active = activeLens === lens.id;
            return (
              <button
                key={lens.id}
                type="button"
                onClick={() => setSection(lens.id as AppSection)}
                className="relative flex items-center gap-1.5 px-3 py-1 rounded-xl text-[11.5px] font-semibold cursor-pointer transition-colors shrink-0"
                style={{ color: active ? "#FFFFFF" : "#94A3B8" }}
                title={`${lens.label} (Press ${lens.kbd})`}
              >
                {active && (
                  <motion.span
                    layoutId="darwin-hub-active-lens"
                    transition={springs.pill}
                    className="absolute inset-0 rounded-xl pointer-events-none"
                    style={{
                      background:
                        "linear-gradient(135deg, rgba(16,185,129,0.22), rgba(6,182,212,0.2))",
                      border: "1px solid rgba(52, 211, 153, 0.42)",
                      boxShadow: "0 0 14px rgba(16, 185, 129, 0.18)",
                    }}
                  />
                )}
                <span className="relative z-10" style={{ color: active ? "#34D399" : "#94A3B8" }}>
                  {lens.icon}
                </span>
                <span className="relative z-10">{lens.label}</span>
                {lens.badge && (
                  <span
                    className="relative z-10 px-1.5 py-0.5 rounded-full text-[9.5px] font-mono font-semibold"
                    style={badgeStyle(lens.badgeTone)}
                  >
                    {lens.badge}
                  </span>
                )}
              </button>
            );
          })}
        </nav>

        {/* RIGHT: QUICK CO-PILOT TRIGGER */}
        <button
          type="button"
          onClick={() => setAiDrawerOpen(true)}
          className="flex items-center gap-1.5 px-2.5 h-7 rounded-xl border text-[11px] font-medium cursor-pointer hover:bg-emerald-500/15 transition-colors text-emerald-300 shrink-0"
          style={{
            backgroundColor: "rgba(16, 185, 129, 0.08)",
            borderColor: "rgba(52, 211, 153, 0.28)",
          }}
          title="Quick Co-Pilot Drawer (Press A)"
        >
          <Bot className="w-3.5 h-3.5" />
          <span className="hidden sm:inline">Co-Pilot</span>
        </button>
      </header>

      {/* UNIFIED STAGE BODY */}
      <div className="flex-1 min-h-0 relative overflow-hidden">
        {activeLens === "darwin" && <DarwinBrainView />}
        {activeLens === "automations" && (
          <Suspense fallback={<LensFallback />}>
            <AutomationsView />
          </Suspense>
        )}
        {activeLens === "mcp" && (
          <Suspense fallback={<LensFallback />}>
            <McpHubView />
          </Suspense>
        )}
      </div>
    </div>
  );
};
