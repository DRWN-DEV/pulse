import React, { Suspense, lazy, useEffect, useMemo } from "react";
import { motion } from "motion/react";
import { Bot, Brain, Cpu, Dna, Sparkles, Workflow } from "lucide-react";
import { springs } from "../../lib/motion";
import { usePulse } from "../../store/PulseContext";
import type { AppSection } from "../../types";
import { DarwinBrainView } from "./DarwinBrainView";

const LocalLlmView = lazy(() =>
  import("../llm/LocalLlmView").then((m) => ({ default: m.LocalLlmView }))
);
const AutomationsView = lazy(() =>
  import("../automations/AutomationsView").then((m) => ({ default: m.AutomationsView }))
);
const McpHubView = lazy(() =>
  import("../mcp/McpHubView").then((m) => ({ default: m.McpHubView }))
);

type DarwinLens = "darwin" | "local_ai" | "automations" | "mcp";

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
    localLlmStatus,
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

  const activeLens: DarwinLens =
    section === "local_ai" || section === "automations" || section === "mcp" ? section : "darwin";

  const enabledFlows = useMemo(() => automations.filter((a) => a.enabled).length, [automations]);
  const waitingApprovals = automationStatus?.waiting_approvals ?? 0;
  const connectedMcp = useMemo(
    () => mcpServers.filter((s) => s.status === "connected").length,
    [mcpServers]
  );

  const lenses: Array<{
    id: DarwinLens;
    label: string;
    shortLabel: string;
    icon: React.ReactNode;
    kbd: string;
    badge?: string;
    badgeTone?: "emerald" | "cyan" | "amber" | "muted";
  }> = [
    {
      id: "darwin",
      label: "3D Constellations",
      shortLabel: "3D Galaxy",
      icon: <Sparkles className="w-3.5 h-3.5" />,
      kbd: "D",
      badge: `${darwinGraph?.nodes.length ?? 0}★`,
      badgeTone: "emerald",
    },
    {
      id: "local_ai",
      label: "AI Core",
      shortLabel: "AI Core",
      icon: <Brain className="w-3.5 h-3.5" />,
      kbd: "L",
      badge: localLlmStatus?.state === "ready" ? "LIVE" : "GPU/API",
      badgeTone: localLlmStatus?.state === "ready" ? "emerald" : "cyan",
    },
    {
      id: "automations",
      label: "Automations",
      shortLabel: "Flows",
      icon: <Workflow className="w-3.5 h-3.5" />,
      kbd: "W",
      badge: waitingApprovals > 0 ? `${waitingApprovals}!` : `${enabledFlows}`,
      badgeTone: waitingApprovals > 0 ? "amber" : enabledFlows > 0 ? "emerald" : "muted",
    },
    {
      id: "mcp",
      label: "MCP Protocol",
      shortLabel: "MCP",
      icon: <Cpu className="w-3.5 h-3.5" />,
      kbd: "M",
      badge: builtinMcp?.running ? `:${builtinMcp.port}` : `${connectedMcp}`,
      badgeTone: builtinMcp?.running ? "emerald" : "muted",
    },
  ];

  const badgeStyle = (tone: "emerald" | "cyan" | "amber" | "muted" | undefined) => {
    if (tone === "amber") {
      return { backgroundColor: "rgba(245, 158, 11, 0.2)", color: "#FBBF24" };
    }
    if (tone === "emerald") {
      return { backgroundColor: "rgba(16, 185, 129, 0.18)", color: "#34D399" };
    }
    if (tone === "cyan") {
      return { backgroundColor: "rgba(34, 211, 238, 0.16)", color: "#67E8F9" };
    }
    return { backgroundColor: "rgba(148, 163, 184, 0.14)", color: "#94A3B8" };
  };

  return (
    <div className="h-full w-full flex flex-col overflow-hidden" style={{ backgroundColor: "#040710" }}>
      {/* UNIFIED FUTURISTIC DARWIN OS COMMAND RIBBON */}
      <header
        className="h-[50px] px-3.5 border-b flex items-center justify-between gap-3 shrink-0 z-30 relative"
        style={{
          background: "linear-gradient(90deg, rgba(6,11,24,0.98) 0%, rgba(7,15,28,0.96) 50%, rgba(6,11,24,0.98) 100%)",
          borderColor: "rgba(52, 211, 153, 0.18)",
        }}
      >
        {/* Subtle glowing bottom hairline */}
        <div
          className="absolute bottom-0 left-0 right-0 h-[1px] pointer-events-none"
          style={{
            background:
              "linear-gradient(90deg, transparent 0%, rgba(16,185,129,0.5) 28%, rgba(34,211,238,0.55) 55%, rgba(139,92,246,0.35) 82%, transparent 100%)",
          }}
        />

        {/* LEFT: DARWIN LIVING ORGANISM CREST */}
        <div className="flex items-center gap-2.5 min-w-0 shrink-0">
          <div
            className="w-8 h-8 rounded-xl flex items-center justify-center shrink-0 relative"
            style={{
              background: "linear-gradient(135deg, rgba(16,185,129,0.24), rgba(6,182,212,0.24))",
              border: "1px solid rgba(52,211,153,0.48)",
              color: "#34D399",
              boxShadow: "0 0 20px rgba(16, 185, 129, 0.25)",
            }}
          >
            <Dna className="w-4 h-4" />
            <span
              className="absolute -top-0.5 -right-0.5 w-2 h-2 rounded-full bg-emerald-400 animate-pulse"
              style={{ boxShadow: "0 0 8px #34D399" }}
            />
          </div>
          <div className="min-w-0">
            <div className="flex items-center gap-1.5">
              <span className="text-[13.5px] font-bold tracking-[0.14em] text-slate-100">DARWIN</span>
              <span className="px-1.5 py-0.5 rounded-full text-[9.5px] font-mono font-bold bg-emerald-500/15 text-emerald-300 border border-emerald-500/35">
                GEN {darwinGraph?.generation ?? 1}
              </span>
            </div>
            <div className="hidden xl:block text-[10px] font-mono text-slate-400 truncate">
              {darwinGraph?.nodes.length ?? 0} stars · {darwinGraph?.total_synapses ?? 0} synapses · Unified Intelligence OS
            </div>
          </div>
        </div>

        {/* CENTER: UNIFIED 4-LENS SEGMENTED SWITCHER */}
        <nav
          className="flex items-center gap-1 p-1 rounded-2xl border overflow-x-auto no-scrollbar"
          style={{
            backgroundColor: "rgba(3, 6, 15, 0.85)",
            borderColor: "rgba(148, 163, 184, 0.16)",
          }}
          aria-label="DARWIN unified modules"
        >
          {lenses.map((lens) => {
            const active = activeLens === lens.id;
            return (
              <button
                key={lens.id}
                type="button"
                onClick={() => setSection(lens.id as AppSection)}
                className="relative flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-[11.5px] font-semibold cursor-pointer transition-colors shrink-0"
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
                        "linear-gradient(135deg, rgba(16,185,129,0.24), rgba(6,182,212,0.22))",
                      border: "1px solid rgba(52, 211, 153, 0.44)",
                      boxShadow: "0 0 18px rgba(16, 185, 129, 0.2)",
                    }}
                  />
                )}
                <span className="relative z-10" style={{ color: active ? "#34D399" : "#94A3B8" }}>
                  {lens.icon}
                </span>
                <span className="relative z-10 hidden sm:inline">{lens.label}</span>
                <span className="relative z-10 sm:hidden">{lens.shortLabel}</span>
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

        {/* RIGHT: LIVE RUNTIME VITALS & CO-PILOT TRIGGER */}
        <div className="flex items-center gap-2 shrink-0">
          <button
            type="button"
            onClick={() => setSection("local_ai")}
            className="hidden lg:flex items-center gap-1.5 px-2.5 h-7 rounded-xl border text-[10.5px] font-mono cursor-pointer hover:bg-white/5 transition-colors"
            style={{
              backgroundColor: "rgba(15, 23, 42, 0.65)",
              borderColor:
                localLlmStatus?.state === "ready"
                  ? "rgba(16, 185, 129, 0.35)"
                  : "rgba(148, 163, 184, 0.18)",
              color: localLlmStatus?.state === "ready" ? "#6EE7B7" : "#94A3B8",
            }}
            title="Active AI Engine Status — Click to configure Local GPU or Cloud APIs"
          >
            <span
              className="w-1.5 h-1.5 rounded-full shrink-0"
              style={{
                backgroundColor: localLlmStatus?.state === "ready" ? "#10B981" : "#64748B",
                boxShadow: localLlmStatus?.state === "ready" ? "0 0 8px #10B981" : "none",
              }}
            />
            <span className="truncate max-w-[115px]">
              {localLlmStatus?.state === "ready"
                ? localLlmStatus.active_model_name ?? "GPU Live"
                : "Standby"}
            </span>
          </button>

          <button
            type="button"
            onClick={() => setAiDrawerOpen(true)}
            className="flex items-center gap-1.5 px-2.5 h-7 rounded-xl border text-[11px] font-semibold cursor-pointer hover:bg-emerald-500/15 transition-colors text-emerald-300"
            style={{
              backgroundColor: "rgba(16, 185, 129, 0.1)",
              borderColor: "rgba(52, 211, 153, 0.32)",
            }}
            title="Toggle Quick Co-Pilot Drawer (Press A)"
          >
            <Bot className="w-3.5 h-3.5" />
            <span className="hidden md:inline">Co-Pilot</span>
          </button>
        </div>
      </header>

      {/* UNIFIED STAGE BODY */}
      <div className="flex-1 min-h-0 relative overflow-hidden">
        {activeLens === "darwin" && <DarwinBrainView />}
        {activeLens === "local_ai" && (
          <Suspense fallback={<LensFallback />}>
            <LocalLlmView />
          </Suspense>
        )}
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
