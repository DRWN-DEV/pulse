import React, { useMemo, useState } from "react";
import {
  ArrowLeft,
  ArrowRight,
  Check,
  Clapperboard,
  Compass,
  Cpu,
  Dna,
  EyeOff,
  FileText,
  Film,
  Flame,
  Globe,
  Layers,
  Lock,
  Plus,
  Radar,
  Shield,
  Sparkles,
  Trash2,
  Unlock,
  Workflow,
  Zap,
} from "lucide-react";
import { CHAMBERS } from "../../lib/chambers";
import { usePulse } from "../../store/PulseContext";
import type { AppSection, WorkflowNodeStatus, WorkflowRigPreset } from "../../types";

const NODE_ICONS: Record<string, React.ReactNode> = {
  plan: <Compass className="w-5 h-5" />,
  notes: <FileText className="w-5 h-5" />,
  studio: <Clapperboard className="w-5 h-5" />,
  editor: <Film className="w-5 h-5" />,
  social: <Globe className="w-5 h-5" />,
  radar: <Flame className="w-5 h-5" />,
  browser: <Radar className="w-5 h-5" />,
};

const NODE_DESCRIPTIONS: Record<string, string> = {
  plan: "Today, Inbox, Week/Month Calendar, Goals & OKRs, Smart Filters & Analytics. Standalone execution power.",
  notes: "Scratchpad Markdown Notes + Clipboard Vault combined into one universal fast-capture knowledge node.",
  studio: "Visual Storyboard Canvas & Caption Vault for creative pre-production and hook structuring.",
  editor: "AI Video Editing Space with editable multi-track timelines, motion graphics, kinetic text, drag-and-drop video analyzer, Reference Style Skills & Antigravity MCP control.",
  social: "Physically isolated persistent WebView2 accounts (TikTok, Telegram, IG, X, YouTube) + Split-View & Focus Shield.",
  radar: "Autonomous 13-source Trends Radar with convergence clustering & velocity spikes.",
  browser: "Ad-free native Rust WebView2 multi-tab browser with Reader Mode, Force Dark & live DOM scraper.",
};

const STATUS_BADGE: Record<string, { label: string; bg: string; color: string; border: string }> = {
  locked: {
    label: "Locked · Pinned",
    bg: "rgba(34, 211, 238, 0.16)",
    color: "#67E8F9",
    border: "rgba(34, 211, 238, 0.5)",
  },
  docked: {
    label: "Docked · Active",
    bg: "rgba(52, 211, 153, 0.14)",
    color: "#6EE7B7",
    border: "rgba(52, 211, 153, 0.45)",
  },
  headless: {
    label: "Headless · Background",
    bg: "rgba(251, 191, 36, 0.14)",
    color: "#FDE68A",
    border: "rgba(251, 191, 36, 0.45)",
  },
  detached: {
    label: "Detached · Dormant (0 RAM)",
    bg: "rgba(148, 163, 184, 0.1)",
    color: "#94A3B8",
    border: "rgba(148, 163, 184, 0.25)",
  },
};

export const WorkflowRigView: React.FC = () => {
  const {
    workflowRig,
    workflowPresets,
    saveWorkflowRig,
    applyWorkflowPreset,
    setWorkflowNodeStatus,
    reorderWorkflowNode,
    setSection,
    pushToast,
    automations,
  } = usePulse();

  const [selectedNodeId, setSelectedNodeId] = useState<string>("editor");
  const [respectLocks, setRespectLocks] = useState(true);
  const [customName, setCustomName] = useState("");
  const [customTagline, setCustomTagline] = useState("");
  const [savingCustom, setSavingCustom] = useState(false);

  const nodes = useMemo(() => {
    const raw = workflowRig?.nodes ?? [];
    return [...raw].sort((a, b) => a.order - b.order);
  }, [workflowRig]);

  const activeSet = useMemo(
    () => new Set(nodes.filter((n) => n.status === "locked" || n.status === "docked").map((n) => n.id)),
    [nodes]
  );

  const selectedNode = nodes.find((n) => n.id === selectedNodeId) ?? nodes[0] ?? null;
  const selectedMeta = CHAMBERS.find((c) => c.id === selectedNode?.id);

  // Orbit geometry for the 7 modular nodes around central DARWIN core
  const orbitPositions = useMemo(() => {
    const cx = 360;
    const cy = 205;
    const rx = 250;
    const ry = 148;
    const map: Record<string, { x: number; y: number }> = {};
    nodes.forEach((n, idx) => {
      const angle = (-Math.PI / 2) + (idx * 2 * Math.PI) / Math.max(nodes.length, 1);
      map[n.id] = {
        x: cx + Math.cos(angle) * rx,
        y: cy + Math.sin(angle) * ry,
      };
    });
    return { cx, cy, map };
  }, [nodes]);

  const handleToggleConduit = async (conduitId: string) => {
    if (!workflowRig) return;
    const next = {
      ...workflowRig,
      conduits: workflowRig.conduits.map((c) =>
        c.id === conduitId ? { ...c, enabled: !c.enabled } : c
      ),
    };
    await saveWorkflowRig(next);
  };

  const handleToggleSubSection = async (nodeId: string, subSection: string) => {
    if (!workflowRig) return;
    const next = {
      ...workflowRig,
      nodes: workflowRig.nodes.map((n) => {
        if (n.id !== nodeId) return n;
        const exists = n.hidden_sections.includes(subSection);
        return {
          ...n,
          hidden_sections: exists
            ? n.hidden_sections.filter((s) => s !== subSection)
            : [...n.hidden_sections, subSection],
        };
      }),
    };
    await saveWorkflowRig(next);
  };

  const handleSaveCustomPreset = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!workflowRig || !customName.trim()) return;
    setSavingCustom(true);
    try {
      const docked = nodes
        .filter((n) => n.status === "locked" || n.status === "docked")
        .map((n) => n.id);
      const locked = nodes.filter((n) => n.status === "locked").map((n) => n.id);
      const firstMeta = CHAMBERS.find((c) => c.id === docked[0]);
      const preset: WorkflowRigPreset = {
        id: `custom_rig_${Date.now().toString(36)}`,
        name: customName.trim(),
        tagline:
          customTagline.trim() ||
          `Custom rig: ${docked.map((d) => d.toUpperCase()).join(" + ")}`,
        color: "#22D3EE",
        icon: "sparkles",
        built_in: false,
        docked_nodes: docked.length > 0 ? docked : ["plan"],
        locked_nodes: locked,
        default_section: (firstMeta?.defaultSection ?? "darwin") as AppSection,
        darwin_modules: workflowRig.darwin_modules,
      };
      const next = {
        ...workflowRig,
        active_preset_id: preset.id,
        custom_presets: [...workflowRig.custom_presets, preset],
      };
      await saveWorkflowRig(next);
      setCustomName("");
      setCustomTagline("");
      pushToast(`Saved custom Workflow Rig "${preset.name}"`, "success");
    } finally {
      setSavingCustom(false);
    }
  };

  const handleDeleteCustomPreset = async (presetId: string) => {
    if (!workflowRig) return;
    const next = {
      ...workflowRig,
      custom_presets: workflowRig.custom_presets.filter((p) => p.id !== presetId),
    };
    await saveWorkflowRig(next);
    pushToast("Deleted custom workflow preset", "info");
  };

  const dependentAutoCount = useMemo(() => {
    if (!selectedNode) return 0;
    const kw =
      selectedNode.id === "radar"
        ? "trend"
        : selectedNode.id === "browser"
          ? "scrape"
          : selectedNode.id === "social"
            ? "social"
            : selectedNode.id === "studio"
              ? "storyboard"
              : "";
    if (!kw) return 0;
    return automations.filter(
      (a) =>
        a.enabled &&
        (a.name.toLowerCase().includes(kw) || JSON.stringify(a.nodes).toLowerCase().includes(kw))
    ).length;
  }, [selectedNode, automations]);

  return (
    <div className="h-full w-full overflow-y-auto px-5 py-4 space-y-5">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <div className="flex items-center gap-2">
            <div
              className="w-8 h-8 rounded-xl flex items-center justify-center border"
              style={{
                background: "linear-gradient(135deg, rgba(34,211,238,0.22), rgba(16,185,129,0.18))",
                borderColor: "rgba(34,211,238,0.45)",
              }}
            >
              <Workflow className="w-4 h-4 text-cyan-300" />
            </div>
            <h1 className="text-[18px] font-bold tracking-tight">
              Modular Workflow Rig &amp; Presets
            </h1>
            <span className="px-2 py-0.5 rounded-full font-mono text-[10px] bg-cyan-500/15 text-cyan-300 border border-cyan-500/30">
              {activeSet.size} / {nodes.length} NODES DOCKED
            </span>
          </div>
          <p className="text-[12px] mt-1" style={{ color: "var(--text-muted)" }}>
            Lock essentials, dock or detach any module, and switch Workflow Presets instantly. Detached nodes hibernate cleanly (0 RAM &amp; leaner local AI prompts) while 100% of your data stays safe and harmonized with DARWIN.
          </p>
        </div>

        <label
          className="flex items-center gap-2 px-3 py-1.5 rounded-xl border text-[11.5px] cursor-pointer"
          style={{
            backgroundColor: "var(--bg-surface)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <Lock className="w-3.5 h-3.5 text-cyan-400" />
          <span>Keep Locked Nodes Across Presets</span>
          <input
            type="checkbox"
            checked={respectLocks}
            onChange={(e) => setRespectLocks(e.target.checked)}
            className="accent-cyan-400"
          />
        </label>
      </div>

      {/* Starter & Custom Workflow Presets */}
      <div className="space-y-2">
        <div className="flex items-center justify-between">
          <span
            className="text-[10.5px] font-semibold uppercase tracking-wider flex items-center gap-1.5"
            style={{ color: "var(--text-muted)" }}
          >
            <Sparkles className="w-3.5 h-3.5 text-amber-400" />
            Workflow Presets (1-Click Blueprints)
          </span>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-2.5">
          {workflowPresets.map((preset) => {
            const isActive = workflowRig?.active_preset_id === preset.id;
            return (
              <div
                key={preset.id}
                onClick={() => void applyWorkflowPreset(preset.id, respectLocks)}
                role="button"
                tabIndex={0}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    void applyWorkflowPreset(preset.id, respectLocks);
                  }
                }}
                className="group relative rounded-2xl border p-3 cursor-pointer transition-all hover:-translate-y-0.5"
                style={{
                  backgroundColor: isActive ? `${preset.color}16` : "var(--bg-surface)",
                  borderColor: isActive ? `${preset.color}88` : "var(--border-subtle)",
                  boxShadow: isActive ? `0 0 22px -8px ${preset.color}88` : "none",
                }}
              >
                <div className="flex items-start justify-between gap-2">
                  <div className="flex items-center gap-2 min-w-0">
                    <span
                      className="w-2.5 h-2.5 rounded-full shrink-0"
                      style={{
                        backgroundColor: preset.color,
                        boxShadow: `0 0 8px ${preset.color}`,
                      }}
                    />
                    <span className="font-semibold text-[12.5px] truncate">{preset.name}</span>
                  </div>
                  {isActive ? (
                    <span className="px-1.5 py-0.5 rounded-md text-[9.5px] font-mono bg-emerald-500/20 text-emerald-300 border border-emerald-500/35 shrink-0 flex items-center gap-0.5">
                      <Check className="w-2.5 h-2.5" /> Active
                    </span>
                  ) : !preset.built_in ? (
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        void handleDeleteCustomPreset(preset.id);
                      }}
                      className="opacity-0 group-hover:opacity-100 p-1 rounded hover:bg-rose-500/20 text-rose-300 transition-opacity cursor-pointer"
                      title="Delete custom preset"
                    >
                      <Trash2 className="w-3 h-3" />
                    </button>
                  ) : null}
                </div>
                <p
                  className="text-[10.5px] mt-1 leading-snug line-clamp-2"
                  style={{ color: "var(--text-muted)" }}
                >
                  {preset.tagline}
                </p>
                <div className="flex flex-wrap gap-1 mt-2">
                  {preset.docked_nodes.map((nid) => {
                    const meta = CHAMBERS.find((c) => c.id === nid);
                    return (
                      <span
                        key={nid}
                        className="px-1.5 py-0.5 rounded text-[9.5px] font-mono border"
                        style={{
                          borderColor: `${meta?.accent ?? "#22D3EE"}44`,
                          color: meta?.accent ?? "#67E8F9",
                          backgroundColor: `${meta?.accent ?? "#22D3EE"}12`,
                        }}
                      >
                        {meta?.label ?? nid}
                      </span>
                    );
                  })}
                </div>
              </div>
            );
          })}
        </div>
      </div>

      {/* Interactive Node Rig Canvas + Selected Node Inspector */}
      <div className="grid grid-cols-1 xl:grid-cols-12 gap-4">
        {/* Visual Orbital Node Rig Graph */}
        <div
          className="xl:col-span-7 rounded-2xl border p-4 relative overflow-hidden"
          style={{
            background:
              "radial-gradient(circle at 50% 48%, rgba(8, 36, 56, 0.72), rgba(3, 10, 18, 0.94))",
            borderColor: "rgba(34, 211, 238, 0.25)",
          }}
        >
          <div className="flex items-center justify-between mb-2">
            <span className="text-[11px] font-semibold uppercase tracking-wider text-cyan-300 flex items-center gap-1.5">
              <Zap className="w-3.5 h-3.5" />
              Live DARWIN Node Circuit — Click Any Node to Dock, Lock, or Detach
            </span>
            <span className="text-[10px] font-mono text-slate-400">
              Click wire badges below to tune Harmony Conduits
            </span>
          </div>

          <div className="w-full overflow-x-auto">
            <svg viewBox="0 0 720 410" className="w-full h-auto max-h-[380px] select-none">
              <defs>
                <radialGradient id="darwinCoreGlow" cx="50%" cy="50%" r="50%">
                  <stop offset="0%" stopColor="rgba(34, 211, 238, 0.35)" />
                  <stop offset="100%" stopColor="rgba(34, 211, 238, 0.0)" />
                </radialGradient>
              </defs>

              {/* Subtle orbital ring */}
              <ellipse
                cx={orbitPositions.cx}
                cy={orbitPositions.cy}
                rx={250}
                ry={148}
                fill="none"
                stroke="rgba(34, 211, 238, 0.14)"
                strokeDasharray="4 6"
              />
              <circle cx={orbitPositions.cx} cy={orbitPositions.cy} r={96} fill="url(#darwinCoreGlow)" />

              {/* Spokes from central DARWIN Core to every active node */}
              {nodes.map((node) => {
                const pos = orbitPositions.map[node.id];
                if (!pos) return null;
                const meta = CHAMBERS.find((c) => c.id === node.id);
                const isOn = node.status === "locked" || node.status === "docked";
                return (
                  <line
                    key={`spoke-${node.id}`}
                    x1={orbitPositions.cx}
                    y1={orbitPositions.cy}
                    x2={pos.x}
                    y2={pos.y}
                    stroke={isOn ? meta?.accent ?? "#22D3EE" : "rgba(148,163,184,0.18)"}
                    strokeWidth={isOn ? 1.8 : 1}
                    strokeDasharray={isOn ? "none" : "4 5"}
                    opacity={isOn ? 0.65 : 0.45}
                  />
                );
              })}

              {/* Cross-node Harmony Conduit curves */}
              {(workflowRig?.conduits ?? []).map((c) => {
                const p1 = orbitPositions.map[c.from_node];
                const p2 = orbitPositions.map[c.to_node];
                if (!p1 || !p2) return null;
                const bothActive = activeSet.has(c.from_node) && activeSet.has(c.to_node) && c.enabled;
                const mx = (p1.x + p2.x) / 2;
                const my = (p1.y + p2.y) / 2;
                const qx = mx + (orbitPositions.cx - mx) * 0.25;
                const qy = my + (orbitPositions.cy - my) * 0.25;
                return (
                  <path
                    key={c.id}
                    d={`M ${p1.x} ${p1.y} Q ${qx} ${qy} ${p2.x} ${p2.y}`}
                    fill="none"
                    stroke={bothActive ? "#34D399" : "rgba(148,163,184,0.14)"}
                    strokeWidth={bothActive ? 2 : 1}
                    strokeDasharray={bothActive ? "6 4" : "3 6"}
                    opacity={bothActive ? 0.8 : 0.25}
                  />
                );
              })}

              {/* Central Anchored DARWIN Heart */}
              <g
                transform={`translate(${orbitPositions.cx}, ${orbitPositions.cy})`}
                className="cursor-pointer"
                onClick={() => setSection("darwin")}
              >
                <circle r={44} fill="rgba(6, 28, 42, 0.96)" stroke="#22D3EE" strokeWidth={2.2} />
                <circle r={52} fill="none" stroke="rgba(34,211,238,0.35)" strokeWidth={1.2} />
                <text
                  textAnchor="middle"
                  y={-4}
                  fill="#ECFEFF"
                  fontSize="12"
                  fontWeight="800"
                  letterSpacing="1.6"
                >
                  DARWIN
                </text>
                <text textAnchor="middle" y={13} fill="#67E8F9" fontSize="8.5" fontFamily="monospace">
                  ANCHORED CORE
                </text>
              </g>

              {/* Orbiting Modular Nodes */}
              {nodes.map((node) => {
                const pos = orbitPositions.map[node.id];
                if (!pos) return null;
                const meta = CHAMBERS.find((c) => c.id === node.id);
                const isSel = selectedNode?.id === node.id;
                const isLocked = node.status === "locked";
                const isDocked = node.status === "docked";
                const isHeadless = node.status === "headless";
                const active = isLocked || isDocked;
                const accent = meta?.accent ?? "#22D3EE";

                return (
                  <g
                    key={node.id}
                    transform={`translate(${pos.x}, ${pos.y})`}
                    className="cursor-pointer"
                    onClick={() => setSelectedNodeId(node.id)}
                  >
                    <rect
                      x={-54}
                      y={-28}
                      width={108}
                      height={56}
                      rx={14}
                      fill={
                        active
                          ? "rgba(8, 25, 39, 0.96)"
                          : isHeadless
                            ? "rgba(38, 29, 12, 0.9)"
                            : "rgba(15, 23, 42, 0.62)"
                      }
                      stroke={isSel ? "#FFFFFF" : active ? accent : "rgba(148,163,184,0.3)"}
                      strokeWidth={isSel ? 2.4 : active ? 1.6 : 1}
                    />
                    <circle
                      cx={-38}
                      cy={-11}
                      r={4.2}
                      fill={
                        isLocked
                          ? "#22D3EE"
                          : isDocked
                            ? "#34D399"
                            : isHeadless
                              ? "#FBBF24"
                              : "#64748B"
                      }
                    />
                    <text
                      x={-28}
                      y={-7}
                      fill={active ? "#F8FAFC" : "#94A3B8"}
                      fontSize="12"
                      fontWeight="700"
                    >
                      {meta?.label ?? node.id}
                    </text>
                    <text
                      x={-38}
                      y={12}
                      fill={isLocked ? "#67E8F9" : isDocked ? "#6EE7B7" : isHeadless ? "#FDE68A" : "#64748B"}
                      fontSize="9"
                      fontFamily="monospace"
                    >
                      {isLocked
                        ? "LOCKED"
                        : isDocked
                          ? `DOCK #${node.order + 1}`
                          : isHeadless
                            ? "HEADLESS"
                            : "DETACHED"}
                    </text>
                  </g>
                );
              })}
            </svg>
          </div>

          {/* Harmony Conduits Strip */}
          <div className="mt-2 pt-3 border-t border-cyan-500/15 space-y-1.5">
            <div className="text-[10px] font-semibold uppercase tracking-wider text-slate-400">
              Active Cross-Node Harmony Conduits
            </div>
            <div className="flex flex-wrap gap-1.5">
              {(workflowRig?.conduits ?? []).map((c) => {
                const live = activeSet.has(c.from_node) && activeSet.has(c.to_node) && c.enabled;
                return (
                  <button
                    key={c.id}
                    type="button"
                    onClick={() => void handleToggleConduit(c.id)}
                    className="px-2.5 py-1 rounded-lg border text-[10.5px] font-medium cursor-pointer transition-all flex items-center gap-1.5"
                    style={{
                      backgroundColor: live ? "rgba(16, 185, 129, 0.14)" : "rgba(15, 23, 42, 0.55)",
                      borderColor: live ? "rgba(52, 211, 153, 0.45)" : "rgba(148, 163, 184, 0.2)",
                      color: live ? "#A7F3D0" : "#94A3B8",
                    }}
                    title={c.action_hint}
                  >
                    <span
                      className="w-1.5 h-1.5 rounded-full"
                      style={{ backgroundColor: live ? "#34D399" : "#64748B" }}
                    />
                    <span>{c.label}</span>
                  </button>
                );
              })}
            </div>
          </div>
        </div>

        {/* Right: Selected Node Inspector + Save Custom Rig */}
        <div className="xl:col-span-5 space-y-3.5">
          {selectedNode && selectedMeta && (
            <div
              className="rounded-2xl border p-4 space-y-3.5"
              style={{
                backgroundColor: "var(--bg-surface)",
                borderColor: `${selectedMeta.accent}44`,
              }}
            >
              <div className="flex items-start justify-between gap-2">
                <div className="flex items-center gap-2.5">
                  <div
                    className="w-10 h-10 rounded-xl flex items-center justify-center border"
                    style={{
                      backgroundColor: `${selectedMeta.accent}1A`,
                      borderColor: `${selectedMeta.accent}55`,
                      color: selectedMeta.accent,
                    }}
                  >
                    {NODE_ICONS[selectedNode.id] ?? <Layers className="w-5 h-5" />}
                  </div>
                  <div>
                    <div className="font-bold text-[15px] flex items-center gap-2">
                      <span>{selectedMeta.label} Node</span>
                      <span
                        className="px-2 py-0.5 rounded-full text-[9.5px] font-mono border"
                        style={{
                          backgroundColor: (STATUS_BADGE[selectedNode.status] ?? STATUS_BADGE.docked).bg,
                          color: (STATUS_BADGE[selectedNode.status] ?? STATUS_BADGE.docked).color,
                          borderColor: (STATUS_BADGE[selectedNode.status] ?? STATUS_BADGE.docked).border,
                        }}
                      >
                        {(STATUS_BADGE[selectedNode.status] ?? STATUS_BADGE.docked).label}
                      </span>
                    </div>
                    <p className="text-[11px] mt-0.5" style={{ color: "var(--text-muted)" }}>
                      {NODE_DESCRIPTIONS[selectedNode.id] ?? selectedMeta.tagline}
                    </p>
                  </div>
                </div>
              </div>

              {/* 4-State Dock Controls */}
              <div className="grid grid-cols-2 gap-2">
                {(
                  [
                    { id: "locked", label: "Lock & Pin", icon: <Lock className="w-3.5 h-3.5" />, desc: "Always stays in dock across presets" },
                    { id: "docked", label: "Dock Active", icon: <Unlock className="w-3.5 h-3.5" />, desc: "Active in current workflow" },
                    { id: "headless", label: "Headless Only", icon: <Cpu className="w-3.5 h-3.5" />, desc: "Hidden UI, keeps automations/AI live" },
                    { id: "detached", label: "Detach Node", icon: <EyeOff className="w-3.5 h-3.5" />, desc: "0 RAM · Data kept safely in SQLite" },
                  ] as { id: WorkflowNodeStatus; label: string; icon: React.ReactNode; desc: string }[]
                ).map((opt) => {
                  const active = selectedNode.status === opt.id;
                  return (
                    <button
                      key={opt.id}
                      type="button"
                      onClick={() => void setWorkflowNodeStatus(selectedNode.id, opt.id)}
                      className="text-left p-2.5 rounded-xl border transition-all cursor-pointer"
                      style={{
                        backgroundColor: active ? `${selectedMeta.accent}1A` : "var(--bg-canvas)",
                        borderColor: active ? `${selectedMeta.accent}80` : "var(--border-subtle)",
                      }}
                    >
                      <div className="flex items-center gap-1.5 text-[11.5px] font-semibold">
                        <span style={{ color: active ? selectedMeta.accent : "var(--text-muted)" }}>
                          {opt.icon}
                        </span>
                        <span>{opt.label}</span>
                      </div>
                      <div className="text-[9.5px] mt-0.5" style={{ color: "var(--text-muted)" }}>
                        {opt.desc}
                      </div>
                    </button>
                  );
                })}
              </div>

              {dependentAutoCount > 0 && selectedNode.status === "detached" && (
                <div
                  className="rounded-xl border px-3 py-2 text-[11px] flex items-center justify-between gap-2"
                  style={{
                    backgroundColor: "rgba(251, 191, 36, 0.1)",
                    borderColor: "rgba(251, 191, 36, 0.4)",
                    color: "#FDE68A",
                  }}
                >
                  <span className="flex items-center gap-1.5">
                    <Shield className="w-3.5 h-3.5 shrink-0" />
                    {dependentAutoCount} enabled automation(s) reference {selectedMeta.label}.
                  </span>
                  <button
                    type="button"
                    onClick={() => void setWorkflowNodeStatus(selectedNode.id, "headless")}
                    className="px-2 py-0.5 rounded bg-amber-400/20 border border-amber-400/40 font-semibold text-[10px] cursor-pointer shrink-0"
                  >
                    Keep Headless
                  </button>
                </div>
              )}

              {/* Dock Reorder & Quick Open */}
              <div className="flex items-center justify-between gap-2 pt-1">
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => void reorderWorkflowNode(selectedNode.id, -1)}
                    className="px-2.5 py-1.5 rounded-lg border text-[11px] font-medium flex items-center gap-1 hover:bg-white/5 cursor-pointer"
                    style={{ borderColor: "var(--border-subtle)" }}
                  >
                    <ArrowLeft className="w-3 h-3" /> Move Up
                  </button>
                  <button
                    type="button"
                    onClick={() => void reorderWorkflowNode(selectedNode.id, 1)}
                    className="px-2.5 py-1.5 rounded-lg border text-[11px] font-medium flex items-center gap-1 hover:bg-white/5 cursor-pointer"
                    style={{ borderColor: "var(--border-subtle)" }}
                  >
                    Move Down <ArrowRight className="w-3 h-3" />
                  </button>
                </div>

                {selectedNode.status !== "detached" && (
                  <button
                    type="button"
                    onClick={() => setSection(selectedMeta.defaultSection)}
                    className="px-3 py-1.5 rounded-lg text-[11px] font-semibold text-slate-950 cursor-pointer hover:brightness-110"
                    style={{ backgroundColor: selectedMeta.accent }}
                  >
                    Open {selectedMeta.label}
                  </button>
                )}
              </div>

              {/* Sub-Views Customization (when node has multiple sub-sections) */}
              {selectedMeta.sections.length > 1 && (
                <div className="pt-2 border-t border-white/10 space-y-1.5">
                  <div className="text-[10px] font-semibold uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
                    Visible Sub-Views Inside {selectedMeta.label}
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {selectedMeta.sections.map((sub) => {
                      const hidden = selectedNode.hidden_sections.includes(sub);
                      return (
                        <button
                          key={sub}
                          type="button"
                          onClick={() => void handleToggleSubSection(selectedNode.id, sub)}
                          className="px-2 py-1 rounded-lg border text-[10.5px] font-medium cursor-pointer transition-colors"
                          style={{
                            backgroundColor: hidden ? "transparent" : `${selectedMeta.accent}18`,
                            borderColor: hidden ? "var(--border-subtle)" : `${selectedMeta.accent}55`,
                            color: hidden ? "var(--text-muted)" : "var(--text-primary)",
                            textDecoration: hidden ? "line-through" : "none",
                          }}
                        >
                          {sub}
                        </button>
                      );
                    })}
                  </div>
                </div>
              )}
            </div>
          )}

          {/* Save Current Rig as Custom Preset */}
          <form
            onSubmit={handleSaveCustomPreset}
            className="rounded-2xl border p-4 space-y-2.5"
            style={{
              backgroundColor: "var(--bg-surface)",
              borderColor: "var(--border-subtle)",
            }}
          >
            <div className="text-[11.5px] font-semibold flex items-center gap-1.5">
              <Dna className="w-3.5 h-3.5 text-cyan-400" />
              Save Current Rig as Reusable Workflow Preset
            </div>
            <input
              value={customName}
              onChange={(e) => setCustomName(e.target.value)}
              placeholder="Preset name (e.g. Client Editing Rig, Morning Focus)..."
              className="w-full px-3 py-1.5 rounded-xl border text-[11.5px] outline-none focus:border-cyan-400/50"
              style={{
                backgroundColor: "var(--bg-canvas)",
                borderColor: "var(--border-subtle)",
              }}
            />
            <div className="flex items-center gap-2">
              <input
                value={customTagline}
                onChange={(e) => setCustomTagline(e.target.value)}
                placeholder="Short workflow flow note (optional)..."
                className="flex-1 px-3 py-1.5 rounded-xl border text-[11.5px] outline-none focus:border-cyan-400/50"
                style={{
                  backgroundColor: "var(--bg-canvas)",
                  borderColor: "var(--border-subtle)",
                }}
              />
              <button
                type="submit"
                disabled={savingCustom || !customName.trim()}
                className="px-3 py-1.5 rounded-xl text-[11.5px] font-semibold text-slate-950 bg-cyan-400 hover:brightness-110 disabled:opacity-50 flex items-center gap-1 cursor-pointer shrink-0"
              >
                <Plus className="w-3.5 h-3.5" />
                Save Rig
              </button>
            </div>
          </form>
        </div>
      </div>
    </div>
  );
};
