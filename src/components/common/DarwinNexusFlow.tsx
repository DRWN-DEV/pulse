import React, { useMemo } from "react";
import { ArrowRight, Clapperboard, Dna, Globe, ListTodo, Radar, Sparkles } from "lucide-react";
import { usePulse } from "../../store/PulseContext";
import type { AppSection } from "../../types";

/**
 * Interactive Holographic Conduit Flow Strip:
 * Visually connects DARWIN (the beating heart) via glowing flowing SVG fiber lines
 * to Plan, Studio, Social, and Trends/Browser — inspired by futuristic glass HUD circuits.
 */
export const DarwinNexusFlow: React.FC = () => {
  const {
    tasks,
    storyboards,
    socialAccounts,
    trendDashboard,
    darwinGraph,
    localLlmStatus,
    automations,
    setSection,
    launchAiPrompt,
  } = usePulse();

  const stats = useMemo(() => {
    const openTasks = tasks.filter((t) => t.status !== "done" && t.status !== "archived").length;
    const warmSocials = socialAccounts.filter((a) => a.runtime_state !== "sleeping").length;
    const enabledFlows = automations.filter((a) => a.enabled).length;
    const trendSignals = trendDashboard?.clusters?.length ?? 0;
    return {
      openTasks,
      boards: storyboards.length,
      warmSocials,
      totalSocials: socialAccounts.length,
      enabledFlows,
      trendSignals,
      stars: darwinGraph?.nodes.length ?? 0,
      gen: darwinGraph?.generation ?? 1,
    };
  }, [automations, darwinGraph, socialAccounts, storyboards.length, tasks, trendDashboard]);

  const nodes: Array<{
    id: string;
    label: string;
    metric: string;
    target: AppSection;
    icon: React.ReactNode;
    accent: string;
  }> = [
    {
      id: "plan",
      label: "Tasks",
      metric: `${stats.openTasks} open`,
      target: "today",
      icon: <ListTodo className="w-3.5 h-3.5" />,
      accent: "#38BDF8",
    },
    {
      id: "studio",
      label: "Studio",
      metric: `${stats.boards} boards`,
      target: "storyboard",
      icon: <Clapperboard className="w-3.5 h-3.5" />,
      accent: "#2DD4BF",
    },
    {
      id: "social",
      label: "Social",
      metric: `${stats.warmSocials}/${stats.totalSocials} live`,
      target: "social",
      icon: <Globe className="w-3.5 h-3.5" />,
      accent: "#34D399",
    },
    {
      id: "radar",
      label: "Radar",
      metric: `${stats.trendSignals} trends`,
      target: "trends",
      icon: <Radar className="w-3.5 h-3.5" />,
      accent: "#22D3EE",
    },
  ];

  return (
    <section
      className="relative rounded-2xl holo-glass px-4 py-3 overflow-hidden"
      aria-label="DARWIN Connected Ecosystem Flow"
    >
      {/* Background Flowing Holographic SVG Fiber Conduits */}
      <svg
        viewBox="0 0 1000 84"
        preserveAspectRatio="none"
        className="absolute inset-0 w-full h-full pointer-events-none opacity-85"
        aria-hidden="true"
      >
        <defs>
          <linearGradient id="darwin-conduit-grad" x1="0%" y1="0%" x2="100%" y2="0%">
            <stop offset="0%" stopColor="#10B981" stopOpacity="0.9" />
            <stop offset="50%" stopColor="#22D3EE" stopOpacity="0.95" />
            <stop offset="100%" stopColor="#2DD4BF" stopOpacity="0.95" />
          </linearGradient>
        </defs>
        {/* Upper converging fiber wave */}
        <path
          d="M 145 42 C 235 42, 245 14, 340 14 L 680 14 C 765 14, 785 42, 855 42"
          fill="none"
          stroke="rgba(34, 211, 238, 0.14)"
          strokeWidth="1.4"
        />
        <path
          d="M 145 42 C 235 42, 245 14, 340 14 L 680 14 C 765 14, 785 42, 855 42"
          fill="none"
          stroke="url(#darwin-conduit-grad)"
          strokeWidth="1.5"
          className="conduit-stream"
        />
        {/* Central spine conduit */}
        <path
          d="M 145 42 L 855 42"
          fill="none"
          stroke="rgba(34, 211, 238, 0.2)"
          strokeWidth="1.6"
        />
        <path
          d="M 145 42 L 855 42"
          fill="none"
          stroke="#22D3EE"
          strokeWidth="1.7"
          className="conduit-stream-fast"
        />
        {/* Lower converging fiber wave */}
        <path
          d="M 145 42 C 235 42, 245 70, 340 70 L 680 70 C 765 70, 785 42, 855 42"
          fill="none"
          stroke="rgba(34, 211, 238, 0.14)"
          strokeWidth="1.4"
        />
        <path
          d="M 145 42 C 235 42, 245 70, 340 70 L 680 70 C 765 70, 785 42, 855 42"
          fill="none"
          stroke="url(#darwin-conduit-grad)"
          strokeWidth="1.5"
          className="conduit-stream-slow"
        />
      </svg>

      <div className="relative z-10 flex flex-wrap items-center justify-between gap-3">
        {/* LEFT: DARWIN BEATING HEART CORE */}
        <button
          type="button"
          onClick={() => setSection("darwin")}
          className="flex items-center gap-2.5 pr-3.5 pl-1.5 py-1.5 rounded-2xl border cursor-pointer transition-all hover:brightness-115 shrink-0"
          style={{
            background: "linear-gradient(135deg, rgba(8, 34, 49, 0.94), rgba(5, 22, 34, 0.94))",
            borderColor: "rgba(34, 211, 238, 0.48)",
            boxShadow: "0 0 22px -6px rgba(34, 211, 238, 0.35)",
          }}
          title="Open DARWIN — 3D Constellations, Unified AI Chat, Automations & MCP"
        >
          <span className="relative w-9 h-9 rounded-xl flex items-center justify-center shrink-0">
            <span className="absolute inset-0 rounded-xl border border-cyan-400/55 darwin-heart-ring" />
            <span
              className="absolute inset-0 rounded-xl darwin-heart-core"
              style={{
                background: "linear-gradient(135deg, rgba(34,211,238,0.28), rgba(16,185,129,0.28))",
                border: "1px solid rgba(34, 211, 238, 0.65)",
              }}
            />
            <Dna className="w-4 h-4 text-cyan-200 relative z-10" />
          </span>
          <div className="text-left">
            <div className="flex items-center gap-1.5">
              <span className="text-[11.5px] font-bold tracking-[0.12em] text-cyan-50">DARWIN</span>
              <span className="px-1.5 py-0.2 rounded-full text-[9px] font-mono font-bold bg-emerald-500/20 text-emerald-300 border border-emerald-400/35">
                G{stats.gen}
              </span>
            </div>
            <div className="text-[10px] font-mono text-cyan-300/80">
              {stats.stars}★ · {stats.enabledFlows} flows ·{" "}
              {localLlmStatus?.state === "ready" ? "GPU Live" : "Ready"}
            </div>
          </div>
        </button>

        {/* CENTER: CONNECTED WORKSPACE NODES */}
        <div className="flex items-center gap-2 flex-wrap flex-1 justify-center">
          {nodes.map((n) => (
            <button
              key={n.id}
              type="button"
              onClick={() => setSection(n.target)}
              className="flex items-center gap-2 px-3 py-1.5 rounded-xl border cursor-pointer transition-all hover:-translate-y-0.5 hover:border-cyan-400/55"
              style={{
                backgroundColor: "rgba(4, 15, 24, 0.88)",
                borderColor: "rgba(34, 211, 238, 0.22)",
                boxShadow: "0 4px 14px -6px rgba(0, 0, 0, 0.6)",
              }}
            >
              <span style={{ color: n.accent }}>{n.icon}</span>
              <div className="text-left leading-tight">
                <div className="text-[11px] font-semibold text-cyan-50">{n.label}</div>
                <div className="text-[9.5px] font-mono" style={{ color: "var(--text-muted)" }}>
                  {n.metric}
                </div>
              </div>
            </button>
          ))}
        </div>

        {/* RIGHT: LUMINOUS CONVERGING CTA PILL */}
        <button
          type="button"
          onClick={() =>
            launchAiPrompt(
              "Give me a crisp Daily Brief combining my @Today tasks, @Goals, and the most relevant stars from DARWIN. Highlight my #1 highest-leverage focus right now."
            )
          }
          className="holo-cta flex items-center gap-1.5 px-3.5 h-9 rounded-xl text-[11.5px] font-bold cursor-pointer shrink-0"
          title="Ask DARWIN to synthesize your live tasks, constellations & priorities"
        >
          <Sparkles className="w-3.5 h-3.5" />
          <span>Sync Brief</span>
          <ArrowRight className="w-3.5 h-3.5" />
        </button>
      </div>
    </section>
  );
};
