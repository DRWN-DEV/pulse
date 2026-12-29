import React, { useCallback, useEffect, useMemo, useState } from "react";
import {
  ArrowUpRight,
  Brain,
  Check,
  Compass,
  Cpu,
  Dna,
  FileText,
  History,
  Link2,
  ListTodo,
  Pin,
  Play,
  Plus,
  RefreshCw,
  Search,
  Send,
  ShieldAlert,
  Sparkles,
  Terminal,
  Trash2,
  Unlink,
  Workflow,
  X,
  Zap,
} from "lucide-react";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type { AiChatMessage, DarwinAskResponse, DarwinNode } from "../../types";
import { AutoGrowTextarea } from "../common/AutoGrowTextarea";
import { MarkdownRenderer } from "../common/MarkdownRenderer";
import { ConstellationCanvas, DARWIN_KIND_COLORS } from "./ConstellationCanvas";

const DARWIN_ENGINES = [
  { id: "auto", label: "Auto (Local GPU → Cloud)" },
  { id: "local", label: "Local GPU Only" },
  { id: "gemini", label: "Gemini API" },
  { id: "anthropic", label: "Claude API" },
  { id: "openai", label: "OpenAI API" },
  { id: "openrouter", label: "OpenRouter" },
  { id: "deepseek", label: "DeepSeek" },
  { id: "groq", label: "Groq" },
  { id: "ollama", label: "Ollama" },
];

export const DarwinBrainView: React.FC = () => {
  const {
    darwinGraph,
    refreshDarwin,
    setSection,
    handoffToTask,
    publishFlowThread,
    pushToast,
    launchAiPrompt,
    localLlmStatus,
    automations,
    runAutomation,
    mcpServers,
    builtinMcp,
  } = usePulse();

  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);
  const [flyToNodeId, setFlyToNodeId] = useState<string | null>(null);
  const [rightMode, setRightMode] = useState<"cortex" | "inspector" | "evolution">("cortex");
  const [cortexChannel, setCortexChannel] = useState<"recall" | "execute">("recall");
  const [constellationFilter, setConstellationFilter] = useState<string>("all");
  const [kindFilter, setKindFilter] = useState<string>("all");
  const [searchTerm, setSearchTerm] = useState("");
  const [showAbsorbBar, setShowAbsorbBar] = useState(false);

  // Instant Cosmic Absorb form
  const [absTitle, setAbsTitle] = useState("");
  const [absContent, setAbsContent] = useState("");
  const [absKind, setAbsKind] = useState("thought");
  const [absAiEnrich, setAbsAiEnrich] = useState(false);
  const [absorbing, setAbsorbing] = useState(false);
  const [evolving, setEvolving] = useState(false);
  const [syncingEco, setSyncingEco] = useState(false);
  const [runningQuickAuto, setRunningQuickAuto] = useState(false);

  // Unified DARWIN Cortex Console state (Graph Recall + Direct OS Execution)
  const [cortexPrompt, setCortexPrompt] = useState("");
  const [cortexAsking, setCortexAsking] = useState(false);
  const [cortexResponse, setCortexResponse] = useState<DarwinAskResponse | null>(null);
  const [execReply, setExecReply] = useState<AiChatMessage | null>(null);
  const [activatedNodeIds, setActivatedNodeIds] = useState<string[]>([]);
  const [activatedEdgeIds, setActivatedEdgeIds] = useState<string[]>([]);

  // Obsidian-style Star Editor state
  const [editTitle, setEditTitle] = useState("");
  const [editContent, setEditContent] = useState("");
  const [editConcepts, setEditConcepts] = useState("");
  const [savingStar, setSavingStar] = useState(false);
  const [linkTargetId, setLinkTargetId] = useState("");
  const [linkRel, setLinkRel] = useState("amplifies");

  useEffect(() => {
    if (!darwinGraph) {
      void refreshDarwin();
    }
  }, [darwinGraph, refreshDarwin]);

  const nodes = darwinGraph?.nodes ?? [];
  const edges = darwinGraph?.edges ?? [];
  const constellations = darwinGraph?.constellations ?? [];
  const evolutionLog = darwinGraph?.evolution_log ?? [];
  const settings = darwinGraph?.settings ?? { ai_engine: "auto", auto_absorb: true, auto_evolve: true };

  const enabledAutomations = useMemo(() => automations.filter((a) => a.enabled), [automations]);
  const primaryAutomation = enabledAutomations[0] ?? automations[0] ?? null;
  const connectedMcpCount = useMemo(
    () => mcpServers.filter((s) => s.status === "connected").length,
    [mcpServers]
  );

  const selectedNode: DarwinNode | null = useMemo(
    () => nodes.find((n) => n.id === selectedNodeId) ?? null,
    [nodes, selectedNodeId]
  );

  // Sync editor fields when user clicks a floating 3D star
  useEffect(() => {
    if (selectedNode) {
      setEditTitle(selectedNode.title);
      setEditContent(selectedNode.content);
      setEditConcepts(selectedNode.concepts.join(", "));
      setRightMode("inspector");
      void api.darwinTouchNode(selectedNode.id).catch(() => {});
    }
  }, [selectedNode?.id]);

  const filteredNodes = useMemo(() => {
    const q = searchTerm.trim().toLowerCase();
    return nodes.filter((n) => {
      if (constellationFilter !== "all" && n.constellation_id !== constellationFilter) return false;
      if (kindFilter !== "all" && n.kind !== kindFilter) return false;
      if (!q) return true;
      return (
        n.title.toLowerCase().includes(q) ||
        n.content.toLowerCase().includes(q) ||
        n.concepts.some((c) => c.toLowerCase().includes(q)) ||
        n.constellation_name.toLowerCase().includes(q)
      );
    });
  }, [constellationFilter, kindFilter, nodes, searchTerm]);

  const visibleNodeIdSet = useMemo(() => new Set(filteredNodes.map((n) => n.id)), [filteredNodes]);
  const filteredEdges = useMemo(
    () => edges.filter((e) => visibleNodeIdSet.has(e.source_id) && visibleNodeIdSet.has(e.target_id)),
    [edges, visibleNodeIdSet]
  );

  const selectedConnections = useMemo(() => {
    if (!selectedNode) return [];
    const nodeMap = new Map(nodes.map((n) => [n.id, n]));
    return edges
      .filter((e) => e.source_id === selectedNode.id || e.target_id === selectedNode.id)
      .map((e) => {
        const otherId = e.source_id === selectedNode.id ? e.target_id : e.source_id;
        return { edge: e, neighbor: nodeMap.get(otherId) ?? null };
      })
      .filter((x) => x.neighbor !== null);
  }, [edges, nodes, selectedNode]);

  const handleSelectNode = useCallback((id: string | null) => {
    setSelectedNodeId(id);
    if (!id) {
      setRightMode("cortex");
    }
  }, []);

  const handlePinNodePosition = useCallback((id: string, x: number, y: number) => {
    void api.darwinUpdateNode({ id, x, y, pinned: true }).catch(() => {});
  }, []);

  const handleEngineChange = async (engine: string) => {
    await api.darwinUpdateSettings({ ...settings, ai_engine: engine });
    await refreshDarwin();
  };

  const handleAbsorbEcosystem = async () => {
    setSyncingEco(true);
    try {
      const res = await api.darwinAbsorbEcosystem();
      await refreshDarwin();
      pushToast(
        `DARWIN absorbed ${res.absorbed} new star(s) & forged ${res.synapses_forged} synapses across Pulse!`,
        "success"
      );
    } catch (err) {
      pushToast(`Absorption error: ${String(err)}`, "error");
    } finally {
      setSyncingEco(false);
    }
  };

  const handleEvolve = async (useAi: boolean) => {
    setEvolving(true);
    try {
      pushToast(
        useAi
          ? `Running DARWIN Evolution Generation ${(darwinGraph?.generation ?? 1) + 1} with AI Synthesis...`
          : "Running Fast Rust Synaptic Evolution...",
        "info"
      );
      const ev = await api.darwinEvolve(useAi, settings.ai_engine);
      await refreshDarwin();
      setRightMode("evolution");
      pushToast(
        `DARWIN evolved to Gen ${ev.generation}: +${ev.syntheses_born} syntheses, +${ev.synapses_forged} synapses (${ev.engine_used})`,
        "success"
      );
    } catch (err) {
      pushToast(`Evolution error: ${String(err)}`, "error");
    } finally {
      setEvolving(false);
    }
  };

  const handleAbsorbThought = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!absTitle.trim() && !absContent.trim()) return;
    setAbsorbing(true);
    try {
      const star = await api.darwinAbsorbThought({
        title: absTitle.trim(),
        content: absContent.trim(),
        kind: absKind,
        run_ai_enrich: absAiEnrich,
        ai_engine: settings.ai_engine,
      });
      await refreshDarwin();
      setAbsTitle("");
      setAbsContent("");
      setShowAbsorbBar(false);
      setSelectedNodeId(star.id);
      setFlyToNodeId(star.id);
      setActivatedNodeIds([star.id]);
      pushToast(`Star "${star.title}" ignited in ${star.constellation_name}!`, "success");
    } catch (err) {
      pushToast(`Could not absorb thought: ${String(err)}`, "error");
    } finally {
      setAbsorbing(false);
    }
  };

  const handleAskCortex = async (
    mode: "ask" | "briefing" | "connections" | "challenge" = "ask",
    customPrompt?: string,
    focusNodeId?: string
  ) => {
    const q = (customPrompt ?? cortexPrompt).trim();
    if (mode === "ask" && !q) return;
    setRightMode("cortex");
    setCortexChannel("recall");
    setCortexAsking(true);
    try {
      const res = await api.darwinAsk({
        question: q,
        mode,
        ai_engine: settings.ai_engine,
        focus_node_id: focusNodeId ?? null,
      });
      setCortexResponse(res);
      setActivatedNodeIds(res.activated_node_ids);
      setActivatedEdgeIds(res.activated_edge_ids);
      if (res.activated_node_ids[0]) {
        setFlyToNodeId(res.activated_node_ids[0]);
      }
      if (!customPrompt) setCortexPrompt("");
      await refreshDarwin();
    } catch (err) {
      pushToast(`DARWIN query failed: ${String(err)}`, "error");
    } finally {
      setCortexAsking(false);
    }
  };

  const handleExecuteOsCommand = async (customPrompt?: string) => {
    const q = (customPrompt ?? cortexPrompt).trim();
    if (!q) return;
    setRightMode("cortex");
    setCortexChannel("execute");
    setCortexAsking(true);
    try {
      const reply = await api.aiChat(
        [
          {
            role: "user",
            content: q,
            timestamp: new Date().toISOString(),
          },
        ],
        true,
        false
      );
      setExecReply(reply);
      if (!customPrompt) setCortexPrompt("");
      await refreshDarwin();
    } catch (err) {
      pushToast(`DARWIN OS execution failed: ${String(err)}`, "error");
    } finally {
      setCortexAsking(false);
    }
  };

  const handleSubmitCortex = () => {
    if (cortexChannel === "execute") {
      void handleExecuteOsCommand();
    } else {
      void handleAskCortex("ask");
    }
  };

  const handleSaveStarEdits = async () => {
    if (!selectedNode) return;
    setSavingStar(true);
    try {
      const concepts = editConcepts
        .split(",")
        .map((c) => c.trim())
        .filter(Boolean);
      await api.darwinUpdateNode({
        id: selectedNode.id,
        title: editTitle.trim() || selectedNode.title,
        content: editContent,
        concepts,
      });
      await refreshDarwin();
      pushToast("Star updated & 3D synapses re-wired!", "success");
    } catch (err) {
      pushToast(`Update failed: ${String(err)}`, "error");
    } finally {
      setSavingStar(false);
    }
  };

  const handleQuickRunFlow = async () => {
    if (!primaryAutomation || runningQuickAuto) return;
    setRunningQuickAuto(true);
    try {
      await runAutomation(primaryAutomation.id);
      pushToast(`Triggered "${primaryAutomation.name}" from DARWIN!`, "success");
    } catch (err) {
      pushToast(`Flow trigger failed: ${String(err)}`, "error");
    } finally {
      setRunningQuickAuto(false);
    }
  };

  return (
    <div className="h-full w-full flex overflow-hidden relative" style={{ backgroundColor: "#03060E" }}>
      {/* LEFT STAGE: FULL-BLEED 3D FLOATING LIVING CONSTELLATIONS */}
      <div className="flex-1 min-w-0 h-full relative overflow-hidden">
        <ConstellationCanvas
          nodes={filteredNodes}
          edges={filteredEdges}
          constellations={constellations}
          selectedNodeId={selectedNodeId}
          activatedNodeIds={activatedNodeIds}
          activatedEdgeIds={activatedEdgeIds}
          flyToNodeId={flyToNodeId}
          onSelectNode={handleSelectNode}
          onPinNodePosition={handlePinNodePosition}
        />

        {/* FLOATING TOP-LEFT SEARCH & CONSTELLATION RADAR HUD */}
        <div className="absolute top-3 left-3 z-10 flex flex-col gap-2 max-w-[248px]">
          <div
            className="flex items-center gap-1.5 h-8 px-2.5 rounded-xl border backdrop-blur-xl shadow-lg"
            style={{
              backgroundColor: "rgba(5, 9, 20, 0.82)",
              borderColor: "rgba(52, 211, 153, 0.22)",
            }}
          >
            <Search className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
            <input
              value={searchTerm}
              onChange={(e) => setSearchTerm(e.target.value)}
              placeholder="Locate star or concept..."
              className="flex-1 min-w-0 bg-transparent text-[11.5px] text-slate-100 outline-none placeholder:text-slate-500"
            />
            {searchTerm && (
              <button type="button" onClick={() => setSearchTerm("")} className="text-slate-400 hover:text-white cursor-pointer">
                <X className="w-3 h-3" />
              </button>
            )}
          </div>

          {constellations.length > 0 && (
            <div
              className="p-2 rounded-xl border backdrop-blur-xl space-y-1 max-h-[210px] overflow-y-auto shadow-lg"
              style={{
                backgroundColor: "rgba(5, 9, 20, 0.78)",
                borderColor: "rgba(148, 163, 184, 0.16)",
              }}
            >
              <div className="text-[9.5px] font-mono font-semibold uppercase tracking-widest text-slate-400 px-1 flex items-center justify-between">
                <span>3D Sectors</span>
                <span>{constellations.length}</span>
              </div>
              <button
                type="button"
                onClick={() => setConstellationFilter("all")}
                className="w-full flex items-center justify-between px-2 py-1 rounded-lg text-[11px] cursor-pointer transition-colors"
                style={{
                  backgroundColor: constellationFilter === "all" ? "rgba(34,211,238,0.16)" : "transparent",
                  color: constellationFilter === "all" ? "#67E8F9" : "#CBD5E1",
                }}
              >
                <span>All Constellations</span>
                <span className="font-mono text-[10px] opacity-70">{nodes.length}</span>
              </button>
              {constellations.map((c) => {
                const act = constellationFilter === c.id;
                return (
                  <button
                    key={c.id}
                    type="button"
                    onClick={() => setConstellationFilter(act ? "all" : c.id)}
                    className="w-full flex items-center gap-2 px-2 py-1 rounded-lg text-[11px] cursor-pointer transition-colors text-left"
                    style={{
                      backgroundColor: act ? `${c.color}24` : "transparent",
                      color: act ? "#FFFFFF" : "#CBD5E1",
                    }}
                  >
                    <span
                      className="w-2 h-2 rounded-full shrink-0"
                      style={{ backgroundColor: c.color, boxShadow: `0 0 8px ${c.color}` }}
                    />
                    <span className="truncate flex-1">{c.name}</span>
                    <span className="font-mono text-[10px] opacity-65 shrink-0">{c.star_count}</span>
                  </button>
                );
              })}
            </div>
          )}

          <select
            value={kindFilter}
            onChange={(e) => setKindFilter(e.target.value)}
            className="h-7 px-2.5 rounded-xl border text-[10.5px] outline-none cursor-pointer backdrop-blur-xl text-slate-200"
            style={{
              backgroundColor: "rgba(5, 9, 20, 0.84)",
              borderColor: "rgba(148, 163, 184, 0.18)",
            }}
          >
            <option value="all">All Star Archetypes</option>
            {Object.entries(DARWIN_KIND_COLORS).map(([k, m]) => (
              <option key={k} value={k}>
                {m.label}
              </option>
            ))}
          </select>
        </div>

        {/* FLOATING TOP-RIGHT HOLOGRAPHIC EVOLUTION CONTROLS */}
        <div
          className="absolute top-3 right-3 z-10 flex items-center gap-1.5 flex-wrap justify-end p-1.5 rounded-2xl border backdrop-blur-xl shadow-xl"
          style={{
            backgroundColor: "rgba(5, 9, 20, 0.84)",
            borderColor: "rgba(52, 211, 153, 0.22)",
          }}
        >
          <select
            value={settings.ai_engine}
            onChange={(e) => void handleEngineChange(e.target.value)}
            className="h-7 px-2 rounded-xl border text-[10.5px] font-medium outline-none cursor-pointer bg-slate-950/90 text-slate-200"
            style={{ borderColor: "rgba(148, 163, 184, 0.2)" }}
            title="Select Local GPU or Cloud AI API for DARWIN Evolution & Graph Reasoning"
          >
            {DARWIN_ENGINES.map((eng) => (
              <option key={eng.id} value={eng.id}>
                {eng.label}
              </option>
            ))}
          </select>

          <button
            type="button"
            onClick={() => setShowAbsorbBar((v) => !v)}
            className="h-7 px-2.5 rounded-xl border text-[11px] font-semibold flex items-center gap-1 cursor-pointer hover:bg-white/10 text-cyan-300 transition-colors"
            style={{
              borderColor: "rgba(34,211,238,0.42)",
              backgroundColor: showAbsorbBar ? "rgba(34,211,238,0.18)" : "rgba(34,211,238,0.06)",
            }}
          >
            <Plus className="w-3.5 h-3.5" />
            Absorb
          </button>

          <button
            type="button"
            disabled={syncingEco}
            onClick={() => void handleAbsorbEcosystem()}
            className="h-7 px-2.5 rounded-xl border text-[11px] font-medium flex items-center gap-1 cursor-pointer hover:bg-white/10 text-slate-200 disabled:opacity-45 transition-colors"
            style={{ borderColor: "rgba(148,163,184,0.22)" }}
            title="Absorb Notes, Trends, Goals, Tasks, Storyboards & Captions from Pulse into 3D stars"
          >
            <RefreshCw className={`w-3 h-3 ${syncingEco ? "animate-spin text-cyan-400" : ""}`} />
            Sync
          </button>

          <button
            type="button"
            disabled={evolving}
            onClick={() => void handleEvolve(true)}
            className="h-7 px-3 rounded-xl text-[11px] font-bold flex items-center gap-1 cursor-pointer transition-all disabled:opacity-55"
            style={{
              background: "linear-gradient(135deg, #10B981, #06B6D4)",
              color: "#031518",
              boxShadow: "0 0 18px rgba(16, 185, 129, 0.34)",
            }}
            title="Run DARWIN Evolution: absorb, wire 3D synapses, prune weak links & synthesize Superstars"
          >
            <Sparkles className={`w-3.5 h-3.5 ${evolving ? "animate-spin" : ""}`} />
            {evolving ? "Evolving..." : "Evolve"}
          </button>
        </div>

        {/* FLOATING BOTTOM-LEFT UNIFIED ECOSYSTEM NEXUS BAR */}
        <div className="absolute bottom-3 left-3 z-10 flex flex-col gap-1.5 max-w-[calc(100%-210px)]">
          <div className="text-[9.5px] font-mono text-slate-400/80 px-1 tracking-wide pointer-events-none select-none">
            3D Space: Drag to orbit · Scroll to zoom · Click any hovering star to fly & inspect
          </div>
          <div
            className="flex items-center gap-1.5 flex-wrap px-2 py-1.5 rounded-2xl border backdrop-blur-xl shadow-lg"
            style={{
              backgroundColor: "rgba(5, 9, 20, 0.82)",
              borderColor: "rgba(148, 163, 184, 0.16)",
            }}
          >
            <button
              type="button"
              onClick={() => setSection("local_ai")}
              className="flex items-center gap-1.5 px-2 py-1 rounded-xl text-[10.5px] font-medium cursor-pointer hover:bg-white/10 transition-colors text-slate-200"
              title="Switch to AI Core Studio (Local GPU & Cloud APIs)"
            >
              <span
                className="w-1.5 h-1.5 rounded-full"
                style={{
                  backgroundColor: localLlmStatus?.state === "ready" ? "#10B981" : "#38BDF8",
                  boxShadow:
                    localLlmStatus?.state === "ready"
                      ? "0 0 8px rgba(16,185,129,0.85)"
                      : "0 0 6px rgba(56,189,248,0.6)",
                }}
              />
              <Brain className="w-3 h-3 text-cyan-300" />
              <span className="truncate max-w-[120px]">
                {localLlmStatus?.state === "ready"
                  ? localLlmStatus.active_model_name ?? "GPU Live"
                  : "AI Core"}
              </span>
            </button>

            <span className="text-slate-700">|</span>

            <div className="flex items-center gap-0.5">
              <button
                type="button"
                onClick={() => setSection("automations")}
                className="flex items-center gap-1.5 px-2 py-1 rounded-xl text-[10.5px] font-medium cursor-pointer hover:bg-white/10 transition-colors text-slate-200"
                title="Switch to Automations Workflows"
              >
                <Workflow className="w-3 h-3 text-emerald-400" />
                <span>
                  {enabledAutomations.length}/{automations.length} Flows
                </span>
              </button>
              {primaryAutomation && (
                <button
                  type="button"
                  disabled={runningQuickAuto}
                  onClick={() => void handleQuickRunFlow()}
                  className="p-1 rounded-lg hover:bg-emerald-500/20 text-emerald-300 cursor-pointer disabled:opacity-40"
                  title={`Quick-run "${primaryAutomation.name}" right now`}
                >
                  <Play className="w-3 h-3" />
                </button>
              )}
            </div>

            <span className="text-slate-700">|</span>

            <button
              type="button"
              onClick={() => setSection("mcp")}
              className="flex items-center gap-1.5 px-2 py-1 rounded-xl text-[10.5px] font-medium cursor-pointer hover:bg-white/10 transition-colors text-slate-200"
              title="Switch to MCP Protocol Hub (58 native tools + external servers)"
            >
              <Cpu className="w-3 h-3 text-violet-400" />
              <span className="font-mono text-[10px]">
                MCP {builtinMcp?.running ? `:${builtinMcp.port}` : "Off"}
              </span>
              {connectedMcpCount > 0 && (
                <span className="text-[9.5px] font-mono text-emerald-300">+{connectedMcpCount}</span>
              )}
            </button>
          </div>
        </div>

        {/* FLOATING INSTANT COSMIC ABSORB FORM */}
        {showAbsorbBar && (
          <form
            onSubmit={(e) => void handleAbsorbThought(e)}
            className="absolute top-14 left-1/2 -translate-x-1/2 z-20 w-[min(480px,92%)] p-3.5 rounded-2xl border backdrop-blur-xl shadow-2xl space-y-2.5"
            style={{
              backgroundColor: "rgba(6, 11, 24, 0.95)",
              borderColor: "rgba(34, 211, 238, 0.45)",
              boxShadow: "0 16px 48px rgba(0, 0, 0, 0.65), 0 0 28px rgba(34, 211, 238, 0.14)",
            }}
          >
            <div className="flex items-center justify-between">
              <span className="text-[12px] font-bold text-cyan-300 flex items-center gap-1.5">
                <Sparkles className="w-3.5 h-3.5" />
                Ignite New 3D Knowledge Star in DARWIN
              </span>
              <button type="button" onClick={() => setShowAbsorbBar(false)} className="text-slate-400 hover:text-white cursor-pointer">
                <X className="w-3.5 h-3.5" />
              </button>
            </div>
            <div className="flex gap-2">
              <input
                autoFocus
                value={absTitle}
                onChange={(e) => setAbsTitle(e.target.value)}
                placeholder="Star title (e.g. Q2 Viral Content Engine Thesis)"
                className="flex-1 h-8 px-2.5 rounded-xl border text-[12px] bg-slate-950/90 text-slate-100 outline-none"
                style={{ borderColor: "rgba(148,163,184,0.22)" }}
              />
              <select
                value={absKind}
                onChange={(e) => setAbsKind(e.target.value)}
                className="h-8 px-2 rounded-xl border text-[11px] bg-slate-950/90 text-slate-200 outline-none"
                style={{ borderColor: "rgba(148,163,184,0.22)" }}
              >
                <option value="thought">Thought</option>
                <option value="note">Note</option>
                <option value="synthesis">Insight</option>
                <option value="goal">Goal</option>
              </select>
            </div>
            <AutoGrowTextarea
              minRows={2}
              maxHeight={160}
              value={absContent}
              onChange={(e) => setAbsContent(e.target.value)}
              placeholder="Write Markdown notes, facts, decisions, or link existing stars with [[Star Title]]..."
              className="w-full p-2.5 rounded-xl border text-[12px] bg-slate-950/90 text-slate-100 outline-none"
              style={{ borderColor: "rgba(148,163,184,0.22)" }}
            />
            <div className="flex items-center justify-between gap-2">
              <label className="flex items-center gap-1.5 text-[11px] text-slate-300 cursor-pointer">
                <input
                  type="checkbox"
                  checked={absAiEnrich}
                  onChange={(e) => setAbsAiEnrich(e.target.checked)}
                  className="accent-emerald-400"
                />
                AI Distill Concepts & Summary
              </label>
              <button
                type="submit"
                disabled={absorbing || (!absTitle.trim() && !absContent.trim())}
                className="px-3.5 py-1.5 rounded-xl text-[11.5px] font-bold cursor-pointer disabled:opacity-45"
                style={{ backgroundColor: "#22D3EE", color: "#031318" }}
              >
                {absorbing ? "Absorbing..." : "Ignite Star & Wire Synapses"}
              </button>
            </div>
          </form>
        )}
      </div>

      {/* RIGHT COGNITIVE CONSOLE: DARWIN CORTEX (RECALL + OS EXECUTE) | STAR INSPECTOR | EVOLUTION DNA */}
      <aside
        className="w-[432px] shrink-0 h-full border-l flex flex-col overflow-hidden"
        style={{
          backgroundColor: "rgba(8, 12, 24, 0.98)",
          borderColor: "rgba(52, 211, 153, 0.14)",
        }}
      >
        {/* Mode Switcher Tabs */}
        <div
          className="p-2 border-b flex items-center gap-1 shrink-0"
          style={{ borderColor: "rgba(148, 163, 184, 0.14)" }}
        >
          {(
            [
              { id: "cortex", label: "DARWIN Cortex", icon: <Sparkles className="w-3.5 h-3.5" /> },
              { id: "inspector", label: selectedNode ? "Star Inspector" : "Inspector", icon: <Compass className="w-3.5 h-3.5" /> },
              { id: "evolution", label: `Evolution (${evolutionLog.length})`, icon: <History className="w-3.5 h-3.5" /> },
            ] as const
          ).map((tab) => {
            const act = rightMode === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                onClick={() => setRightMode(tab.id)}
                className="flex-1 flex items-center justify-center gap-1.5 py-1.5 px-2 rounded-lg text-[11px] font-semibold cursor-pointer transition-colors"
                style={{
                  backgroundColor: act ? "rgba(52, 211, 153, 0.16)" : "transparent",
                  color: act ? "#34D399" : "#94A3B8",
                }}
              >
                {tab.icon}
                <span className="truncate">{tab.label}</span>
              </button>
            );
          })}
        </div>

        {/* PANEL 1: UNIFIED DARWIN CORTEX (3D GRAPH RECALL + 58-TOOL OS EXECUTION) */}
        {rightMode === "cortex" && (
          <div className="flex-1 min-h-0 flex flex-col overflow-hidden">
            {/* Dual Channel Switcher + Cognitive Directives */}
            <div className="p-3 border-b space-y-2.5 shrink-0" style={{ borderColor: "rgba(148,163,184,0.12)" }}>
              <div
                className="grid grid-cols-2 gap-1 p-1 rounded-xl border"
                style={{ backgroundColor: "rgba(4, 7, 15, 0.85)", borderColor: "rgba(148,163,184,0.16)" }}
              >
                <button
                  type="button"
                  onClick={() => setCortexChannel("recall")}
                  className="py-1.5 px-2 rounded-lg text-[11px] font-semibold flex items-center justify-center gap-1.5 cursor-pointer transition-all"
                  style={{
                    backgroundColor: cortexChannel === "recall" ? "rgba(16,185,129,0.2)" : "transparent",
                    color: cortexChannel === "recall" ? "#34D399" : "#94A3B8",
                  }}
                >
                  <Dna className="w-3.5 h-3.5" />
                  3D Graph Recall
                </button>
                <button
                  type="button"
                  onClick={() => setCortexChannel("execute")}
                  className="py-1.5 px-2 rounded-lg text-[11px] font-semibold flex items-center justify-center gap-1.5 cursor-pointer transition-all"
                  style={{
                    backgroundColor: cortexChannel === "execute" ? "rgba(34,211,238,0.18)" : "transparent",
                    color: cortexChannel === "execute" ? "#67E8F9" : "#94A3B8",
                  }}
                >
                  <Terminal className="w-3.5 h-3.5" />
                  Execute OS (58 Tools)
                </button>
              </div>

              {cortexChannel === "recall" ? (
                <div className="grid grid-cols-3 gap-1.5">
                  <button
                    type="button"
                    disabled={cortexAsking}
                    onClick={() => void handleAskCortex("briefing")}
                    className="p-2 rounded-xl border text-left hover:border-emerald-400/50 cursor-pointer transition-colors"
                    style={{ backgroundColor: "rgba(16,185,129,0.08)", borderColor: "rgba(16,185,129,0.28)" }}
                  >
                    <Zap className="w-3.5 h-3.5 text-emerald-400 mb-1" />
                    <div className="text-[10.5px] font-semibold text-slate-100">Daily Brief</div>
                  </button>
                  <button
                    type="button"
                    disabled={cortexAsking}
                    onClick={() => void handleAskCortex("connections")}
                    className="p-2 rounded-xl border text-left hover:border-cyan-400/50 cursor-pointer transition-colors"
                    style={{ backgroundColor: "rgba(6,182,212,0.08)", borderColor: "rgba(6,182,212,0.28)" }}
                  >
                    <Link2 className="w-3.5 h-3.5 text-cyan-400 mb-1" />
                    <div className="text-[10.5px] font-semibold text-slate-100">Hidden Links</div>
                  </button>
                  <button
                    type="button"
                    disabled={cortexAsking}
                    onClick={() => void handleAskCortex("challenge")}
                    className="p-2 rounded-xl border text-left hover:border-rose-400/50 cursor-pointer transition-colors"
                    style={{ backgroundColor: "rgba(244,63,94,0.08)", borderColor: "rgba(244,63,94,0.28)" }}
                  >
                    <ShieldAlert className="w-3.5 h-3.5 text-rose-400 mb-1" />
                    <div className="text-[10.5px] font-semibold text-slate-100">Blindspots</div>
                  </button>
                </div>
              ) : (
                <div className="flex items-center justify-between gap-2 text-[10.5px] text-slate-400 px-0.5">
                  <span>Direct autonomous tool execution across Pulse, Flows & MCP.</span>
                  <button
                    type="button"
                    onClick={() => setSection("local_ai")}
                    className="shrink-0 inline-flex items-center gap-1 text-cyan-300 hover:underline font-medium cursor-pointer"
                  >
                    Full AI Core
                    <ArrowUpRight className="w-3 h-3" />
                  </button>
                </div>
              )}
            </div>

            {/* Response Stage */}
            <div className="flex-1 overflow-y-auto p-3.5 space-y-3">
              {cortexAsking ? (
                <div className="py-12 text-center space-y-3">
                  <div className="w-10 h-10 rounded-full mx-auto border-2 border-emerald-400 border-t-transparent animate-spin" />
                  <div className="text-[12px] font-medium text-emerald-300">
                    {cortexChannel === "execute"
                      ? "DARWIN AI Core Executing Workspace Command..."
                      : "Traversing 3D Constellation Synapses & Synthesizing..."}
                  </div>
                </div>
              ) : cortexChannel === "execute" ? (
                !execReply ? (
                  <div className="py-8 text-center space-y-3">
                    <div className="w-12 h-12 rounded-2xl mx-auto flex items-center justify-center bg-cyan-500/12 text-cyan-400 border border-cyan-500/25">
                      <Terminal className="w-6 h-6" />
                    </div>
                    <div className="space-y-1.5 px-3">
                      <div className="text-[13.5px] font-bold text-slate-100">DARWIN Direct OS Execution</div>
                      <p className="text-[11.5px] leading-relaxed text-slate-400">
                        Command DARWIN to act directly across your entire Pulse ecosystem — create schedules, run Trend Sweeps, launch Automations, build Storyboards, or invoke connected MCP servers.
                      </p>
                    </div>
                    <div className="flex flex-wrap justify-center gap-1.5 pt-1">
                      {[
                        "What are my top priorities today?",
                        "Run a trends sweep and absorb top signals",
                        "List my active automations",
                      ].map((sample) => (
                        <button
                          key={sample}
                          type="button"
                          onClick={() => void handleExecuteOsCommand(sample)}
                          className="px-2.5 py-1 rounded-lg border text-[10.5px] text-slate-300 hover:text-cyan-300 hover:border-cyan-400/40 cursor-pointer transition-colors"
                          style={{ borderColor: "rgba(148,163,184,0.2)", backgroundColor: "rgba(15,23,42,0.5)" }}
                        >
                          {sample}
                        </button>
                      ))}
                    </div>
                  </div>
                ) : (
                  <div className="space-y-3">
                    {execReply.tool_calls && execReply.tool_calls.length > 0 && (
                      <div className="flex flex-wrap gap-1">
                        {execReply.tool_calls.map((tc, i) => (
                          <span
                            key={`${tc.tool_name}-${i}`}
                            className="px-2 py-0.5 rounded-md font-mono text-[10px] border"
                            style={{
                              backgroundColor: tc.is_error ? "rgba(244,63,94,0.12)" : "rgba(34,211,238,0.12)",
                              borderColor: tc.is_error ? "rgba(244,63,94,0.35)" : "rgba(34,211,238,0.3)",
                              color: tc.is_error ? "#FDA4AF" : "#67E8F9",
                            }}
                          >
                            {tc.server_name} → {tc.tool_name}
                          </span>
                        ))}
                      </div>
                    )}
                    <div
                      className="p-3.5 rounded-2xl border text-[12px] leading-relaxed text-slate-100"
                      style={{ backgroundColor: "rgba(15, 23, 42, 0.72)", borderColor: "rgba(34, 211, 238, 0.28)" }}
                    >
                      <MarkdownRenderer content={execReply.content} />
                    </div>
                    <div className="grid grid-cols-2 gap-1.5">
                      <button
                        type="button"
                        onClick={async () => {
                          const star = await api.darwinAbsorbThought({
                            title: `DARWIN Action Output (${new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })})`,
                            content: execReply.content,
                            kind: "synthesis",
                          });
                          await refreshDarwin();
                          setSelectedNodeId(star.id);
                          setFlyToNodeId(star.id);
                          pushToast("Absorbed AI execution output into 3D constellation!", "success");
                        }}
                        className="flex items-center justify-center gap-1.5 py-1.5 px-2 rounded-xl border text-[10.5px] font-semibold cursor-pointer text-emerald-300"
                        style={{ backgroundColor: "rgba(52,211,153,0.12)", borderColor: "rgba(52,211,153,0.35)" }}
                      >
                        <Sparkles className="w-3 h-3" />
                        Absorb as Star
                      </button>
                      <button
                        type="button"
                        onClick={() => setSection("local_ai")}
                        className="flex items-center justify-center gap-1.5 py-1.5 px-2 rounded-xl border text-[10.5px] cursor-pointer hover:bg-white/5 text-cyan-300"
                        style={{ borderColor: "rgba(34,211,238,0.28)" }}
                      >
                        <Brain className="w-3 h-3" />
                        Open Full AI Core
                      </button>
                    </div>
                  </div>
                )
              ) : !cortexResponse ? (
                <div className="py-8 text-center space-y-3">
                  <div className="w-12 h-12 rounded-2xl mx-auto flex items-center justify-center bg-emerald-500/12 text-emerald-400 border border-emerald-500/25">
                    <Dna className="w-6 h-6" />
                  </div>
                  <div className="space-y-1.5 px-3">
                    <div className="text-[13.5px] font-bold text-slate-100">DARWIN Cortex Online</div>
                    <p className="text-[11.5px] leading-relaxed text-slate-400">
                      Ask across your entire absorbed 3D universe — Notes, Breakout Trends, Goals, Tasks, Storyboards & Insights. DARWIN traverses 2-hop synapses, illuminates the active 3D pathway, and strengthens recalled memory via Hebbian plasticity.
                    </p>
                  </div>
                </div>
              ) : (
                <div className="space-y-3">
                  <div className="flex items-center justify-between text-[10px] font-mono text-emerald-400">
                    <span className="flex items-center gap-1">
                      <Cpu className="w-3 h-3" />
                      {cortexResponse.engine_used}
                    </span>
                    <span>
                      {cortexResponse.activated_node_ids.length} stars · {cortexResponse.activated_edge_ids.length} synapses lit
                    </span>
                  </div>

                  <div
                    className="p-3.5 rounded-2xl border text-[12px] leading-relaxed text-slate-100"
                    style={{ backgroundColor: "rgba(15, 23, 42, 0.72)", borderColor: "rgba(52, 211, 153, 0.28)" }}
                  >
                    <MarkdownRenderer content={cortexResponse.answer} />
                  </div>

                  {cortexResponse.cited_nodes.length > 0 && (
                    <div className="space-y-1.5">
                      <div className="text-[10px] font-semibold uppercase tracking-wider text-slate-400">
                        Illuminated 3D Synaptic Pathway (Click to Fly)
                      </div>
                      <div className="flex flex-wrap gap-1.5">
                        {cortexResponse.cited_nodes.slice(0, 10).map((cn) => {
                          const col = DARWIN_KIND_COLORS[cn.kind]?.color ?? "#94A3B8";
                          return (
                            <button
                              key={cn.id}
                              type="button"
                              onClick={() => {
                                setSelectedNodeId(cn.id);
                                setFlyToNodeId(cn.id);
                              }}
                              className="inline-flex items-center gap-1.5 px-2 py-1 rounded-lg border text-[10.5px] cursor-pointer hover:bg-white/10 text-slate-200 max-w-[200px]"
                              style={{ borderColor: `${col}55`, backgroundColor: `${col}12` }}
                            >
                              <span className="w-2 h-2 rounded-full shrink-0" style={{ backgroundColor: col }} />
                              <span className="truncate">{cn.title}</span>
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  )}

                  {/* Recursive Self-Evolution & Cross-Lens Actions */}
                  <div className="grid grid-cols-2 gap-1.5 pt-1">
                    <button
                      type="button"
                      onClick={async () => {
                        const star = await api.darwinAbsorbThought({
                          title: cortexResponse.suggested_synthesis_title,
                          content: cortexResponse.answer,
                          kind: "synthesis",
                        });
                        await refreshDarwin();
                        setSelectedNodeId(star.id);
                        setFlyToNodeId(star.id);
                        pushToast("DARWIN absorbed its synthesis as a permanent 3D Superstar!", "success");
                      }}
                      className="flex items-center justify-center gap-1.5 py-1.5 px-2 rounded-xl border text-[10.5px] font-semibold cursor-pointer"
                      style={{
                        backgroundColor: "rgba(52,211,153,0.14)",
                        borderColor: "rgba(52,211,153,0.38)",
                        color: "#34D399",
                      }}
                    >
                      <Sparkles className="w-3 h-3" />
                      Absorb Superstar
                    </button>
                    <button
                      type="button"
                      onClick={async () => {
                        await api.createNote({
                          title: cortexResponse.suggested_synthesis_title,
                          content_md: cortexResponse.answer,
                        });
                        publishFlowThread({
                          label: "Saved DARWIN brief to Scratchpad",
                          actionLabel: "Open Scratchpad",
                          accent: "#34D399",
                          run: () => setSection("notes"),
                        });
                        pushToast("Saved DARWIN synthesis to Scratchpad!", "success");
                      }}
                      className="flex items-center justify-center gap-1.5 py-1.5 px-2 rounded-xl border text-[10.5px] cursor-pointer hover:bg-white/5 text-slate-200"
                      style={{ borderColor: "rgba(148,163,184,0.22)" }}
                    >
                      <FileText className="w-3 h-3 text-indigo-400" />
                      Save → Scratchpad
                    </button>
                  </div>
                  <button
                    type="button"
                    onClick={() =>
                      launchAiPrompt(
                        `Turn this DARWIN Constellation synthesis into concrete tasks, automations, or storyboard actions:\n\n${cortexResponse.answer}`
                      )
                    }
                    className="w-full flex items-center justify-center gap-1.5 py-1.5 px-2.5 rounded-xl border text-[10.5px] font-medium cursor-pointer hover:bg-cyan-500/10 text-cyan-300 transition-colors"
                    style={{ borderColor: "rgba(34,211,238,0.28)" }}
                  >
                    <Brain className="w-3.5 h-3.5" />
                    Continue & Execute in AI Core Studio
                    <ArrowUpRight className="w-3 h-3" />
                  </button>
                </div>
              )}
            </div>

            {/* Unified Cortex Composer */}
            <form
              onSubmit={(e) => {
                e.preventDefault();
                handleSubmitCortex();
              }}
              className="p-3 border-t flex items-end gap-2 shrink-0"
              style={{ borderColor: "rgba(148, 163, 184, 0.14)", backgroundColor: "rgba(5, 8, 16, 0.94)" }}
            >
              <AutoGrowTextarea
                minRows={1}
                maxHeight={140}
                value={cortexPrompt}
                onChange={(e) => setCortexPrompt(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && !e.shiftKey) {
                    e.preventDefault();
                    handleSubmitCortex();
                  }
                }}
                placeholder={
                  cortexChannel === "execute"
                    ? "Command DARWIN to act on Pulse, Flows or MCP... (Enter)"
                    : "Query DARWIN's 3D Constellation memory... (Enter)"
                }
                className="flex-1 p-2.5 rounded-xl border text-[12px] bg-slate-950/90 text-slate-100 outline-none placeholder:text-slate-500"
                style={{ borderColor: "rgba(148, 163, 184, 0.22)" }}
              />
              <button
                type="submit"
                disabled={cortexAsking || !cortexPrompt.trim()}
                className="h-9 px-3 rounded-xl font-semibold flex items-center justify-center cursor-pointer disabled:opacity-40 shrink-0"
                style={{
                  backgroundColor: cortexChannel === "execute" ? "#22D3EE" : "#10B981",
                  color: "#031712",
                }}
              >
                <Send className="w-4 h-4" />
              </button>
            </form>
          </div>
        )}

        {/* PANEL 2: OBSIDIAN-STYLE STAR INSPECTOR & [[WIKILINK]] EDITOR */}
        {rightMode === "inspector" && (
          <div className="flex-1 overflow-y-auto p-3.5 space-y-3.5">
            {!selectedNode ? (
              <div className="py-12 text-center text-[12px] text-slate-400">
                Click any floating 3D star to fly in, edit Markdown & `[[wikilinks]]`, or traverse its living synapses.
              </div>
            ) : (
              <>
                {/* Star Header */}
                <div className="flex items-start justify-between gap-2">
                  <div className="flex items-center gap-1.5 flex-wrap">
                    <span
                      className="px-2 py-0.5 rounded-md text-[10px] font-bold uppercase"
                      style={{
                        backgroundColor: `${DARWIN_KIND_COLORS[selectedNode.kind]?.color ?? "#94A3B8"}22`,
                        color: DARWIN_KIND_COLORS[selectedNode.kind]?.color ?? "#94A3B8",
                      }}
                    >
                      {DARWIN_KIND_COLORS[selectedNode.kind]?.label ?? selectedNode.kind}
                    </span>
                    <span className="text-[10px] font-mono text-slate-400">
                      Gen {selectedNode.evolution_gen} · {Math.round(selectedNode.luminosity * 100)}% Lum · {selectedNode.access_count} recalls
                    </span>
                  </div>
                  <div className="flex items-center gap-1 shrink-0">
                    <button
                      type="button"
                      onClick={async () => {
                        await api.darwinUpdateNode({ id: selectedNode.id, pinned: !selectedNode.pinned });
                        await refreshDarwin();
                      }}
                      className="p-1 rounded hover:bg-white/10 cursor-pointer"
                      style={{ color: selectedNode.pinned ? "#22D3EE" : "#94A3B8" }}
                      title={selectedNode.pinned ? "Unpin star position" : "Pin star position"}
                    >
                      <Pin className="w-3.5 h-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={async () => {
                        await api.darwinDeleteNode(selectedNode.id);
                        setSelectedNodeId(null);
                        await refreshDarwin();
                        pushToast("Deleted star from DARWIN", "info");
                      }}
                      className="p-1 rounded hover:bg-rose-500/15 text-slate-400 hover:text-rose-400 cursor-pointer"
                      title="Delete star"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>

                {/* A-MEM Evolved Takeaway Banner */}
                {selectedNode.evolved_summary && (
                  <div
                    className="p-2.5 rounded-xl border space-y-1"
                    style={{ backgroundColor: "rgba(52,211,153,0.08)", borderColor: "rgba(52,211,153,0.3)" }}
                  >
                    <div className="text-[10px] font-bold text-emerald-300 flex items-center gap-1">
                      <Dna className="w-3 h-3" />
                      Evolved Memory Synthesis
                    </div>
                    <p className="text-[11.5px] text-slate-200 leading-relaxed">{selectedNode.evolved_summary}</p>
                  </div>
                )}

                {/* Editable Obsidian-style Fields */}
                <div className="space-y-2">
                  <input
                    value={editTitle}
                    onChange={(e) => setEditTitle(e.target.value)}
                    className="w-full px-2.5 py-1.5 rounded-xl border text-[13px] font-bold bg-slate-950/80 text-slate-100 outline-none"
                    style={{ borderColor: "rgba(148,163,184,0.2)" }}
                  />
                  <AutoGrowTextarea
                    minRows={5}
                    maxHeight={320}
                    value={editContent}
                    onChange={(e) => setEditContent(e.target.value)}
                    placeholder="Write Markdown notes or link other stars via [[Star Title]]..."
                    className="w-full p-2.5 rounded-xl border text-[12px] font-mono bg-slate-950/80 text-slate-200 outline-none"
                    style={{ borderColor: "rgba(148,163,184,0.2)" }}
                  />
                  <div className="space-y-1">
                    <label className="text-[10px] uppercase tracking-wider text-slate-400">
                      Concepts (comma separated)
                    </label>
                    <input
                      value={editConcepts}
                      onChange={(e) => setEditConcepts(e.target.value)}
                      className="w-full h-7 px-2.5 rounded-lg border text-[11px] font-mono bg-slate-950/80 text-cyan-300 outline-none"
                      style={{ borderColor: "rgba(148,163,184,0.2)" }}
                    />
                  </div>
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      disabled={savingStar}
                      onClick={() => void handleSaveStarEdits()}
                      className="flex-1 py-1.5 rounded-xl text-[11.5px] font-semibold flex items-center justify-center gap-1.5 cursor-pointer"
                      style={{ backgroundColor: "#22D3EE", color: "#031318" }}
                    >
                      <Check className="w-3.5 h-3.5" />
                      {savingStar ? "Saving..." : "Save & Re-Wire"}
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        void handleAskCortex(
                          "ask",
                          `Analyze "${selectedNode.title}" in the context of its connected stars in my 3D Constellation Brain. What non-obvious opportunities, risks, or next actions emerge?`,
                          selectedNode.id
                        )
                      }
                      className="px-2.5 py-1.5 rounded-xl border text-[11px] font-semibold text-emerald-300 hover:bg-emerald-500/15 cursor-pointer flex items-center gap-1"
                      style={{ borderColor: "rgba(52,211,153,0.4)" }}
                      title="Analyze this star and its 2-hop neighbors in DARWIN Cortex"
                    >
                      <Sparkles className="w-3.5 h-3.5" />
                      Analyze
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        launchAiPrompt(
                          `Work with DARWIN star "${selectedNode.title}" (${selectedNode.constellation_name}):\n${selectedNode.evolved_summary || selectedNode.content}\n\nPropose concrete next actions across my tasks, storyboards, or automations.`
                        )
                      }
                      className="p-1.5 rounded-xl border hover:bg-cyan-500/15 text-cyan-300 cursor-pointer"
                      style={{ borderColor: "rgba(34,211,238,0.3)" }}
                      title="Send Star to AI Core Studio"
                    >
                      <Brain className="w-3.5 h-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        void handoffToTask({
                          title: `Act on DARWIN star: ${selectedNode.title}`,
                          notesMd: selectedNode.evolved_summary || selectedNode.content,
                          horizon: "today",
                        })
                      }
                      className="p-1.5 rounded-xl border hover:bg-white/10 text-amber-300 cursor-pointer"
                      style={{ borderColor: "rgba(148,163,184,0.2)" }}
                      title="Create Today Task from Star"
                    >
                      <ListTodo className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>

                {/* Manual Synapse Linker */}
                <div
                  className="p-2.5 rounded-xl border space-y-2"
                  style={{ backgroundColor: "rgba(15,23,42,0.65)", borderColor: "rgba(148,163,184,0.16)" }}
                >
                  <div className="text-[10.5px] font-semibold text-slate-300 flex items-center gap-1.5">
                    <Link2 className="w-3.5 h-3.5 text-cyan-400" />
                    Forge Manual Synapse
                  </div>
                  <div className="flex items-center gap-1.5">
                    <select
                      value={linkTargetId}
                      onChange={(e) => setLinkTargetId(e.target.value)}
                      className="flex-1 min-w-0 h-7 px-2 rounded-lg border text-[11px] bg-slate-950 text-slate-200 outline-none"
                      style={{ borderColor: "rgba(148,163,184,0.2)" }}
                    >
                      <option value="">Select target star...</option>
                      {nodes
                        .filter((n) => n.id !== selectedNode.id)
                        .slice(0, 60)
                        .map((n) => (
                          <option key={n.id} value={n.id}>
                            {n.title} ({n.kind})
                          </option>
                        ))}
                    </select>
                    <select
                      value={linkRel}
                      onChange={(e) => setLinkRel(e.target.value)}
                      className="h-7 px-1.5 rounded-lg border text-[10.5px] bg-slate-950 text-slate-200 outline-none"
                      style={{ borderColor: "rgba(148,163,184,0.2)" }}
                    >
                      <option value="amplifies">amplifies</option>
                      <option value="evolves_from">evolves_from</option>
                      <option value="causal">causal</option>
                      <option value="contradicts">contradicts</option>
                      <option value="inspired_by">inspired_by</option>
                    </select>
                    <button
                      type="button"
                      disabled={!linkTargetId}
                      onClick={async () => {
                        if (!linkTargetId) return;
                        await api.darwinLinkNodes(selectedNode.id, linkTargetId, linkRel, "User-forged synapse");
                        setLinkTargetId("");
                        await refreshDarwin();
                        pushToast("Synapse forged!", "success");
                      }}
                      className="h-7 px-2.5 rounded-lg text-[10.5px] font-semibold cursor-pointer disabled:opacity-40"
                      style={{ backgroundColor: "#34D399", color: "#031518" }}
                    >
                      Link
                    </button>
                  </div>
                </div>

                {/* Connected Synapses List */}
                <div className="space-y-1.5">
                  <div className="text-[10.5px] font-semibold uppercase tracking-wider text-slate-400">
                    Connected Synapses ({selectedConnections.length})
                  </div>
                  {selectedConnections.length === 0 ? (
                    <div className="text-[11px] text-slate-500">
                      No synapses yet — click <strong>Evolve</strong> or link a star above!
                    </div>
                  ) : (
                    selectedConnections.map(({ edge, neighbor }) => (
                      <div
                        key={edge.id}
                        className="p-2 rounded-xl border flex items-center justify-between gap-2 hover:border-cyan-500/40 cursor-pointer"
                        style={{ backgroundColor: "rgba(15,23,42,0.55)", borderColor: "rgba(148,163,184,0.14)" }}
                        onClick={() => {
                          if (neighbor) {
                            setSelectedNodeId(neighbor.id);
                            setFlyToNodeId(neighbor.id);
                          }
                        }}
                      >
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-1.5">
                            <span
                              className="w-2 h-2 rounded-full shrink-0"
                              style={{ backgroundColor: DARWIN_KIND_COLORS[neighbor?.kind ?? "thought"]?.color ?? "#94A3B8" }}
                            />
                            <span className="text-[11.5px] font-medium text-slate-100 truncate">
                              {neighbor?.title}
                            </span>
                          </div>
                          <div className="text-[10px] font-mono text-slate-400 truncate mt-0.5">
                            {edge.relation_type} · {Math.round(edge.weight * 100)}% {edge.evidence ? `· ${edge.evidence}` : ""}
                          </div>
                        </div>
                        <button
                          type="button"
                          onClick={async (e) => {
                            e.stopPropagation();
                            await api.darwinDeleteEdge(edge.id);
                            await refreshDarwin();
                          }}
                          className="p-1 rounded hover:bg-rose-500/15 text-slate-500 hover:text-rose-400 cursor-pointer shrink-0"
                          title="Remove synapse"
                        >
                          <Unlink className="w-3 h-3" />
                        </button>
                      </div>
                    ))
                  )}
                </div>
              </>
            )}
          </div>
        )}

        {/* PANEL 3: EVOLUTIONARY DNA LOG */}
        {rightMode === "evolution" && (
          <div className="flex-1 overflow-y-auto p-3.5 space-y-2.5">
            <div className="flex items-center justify-between">
              <span className="text-[11px] font-semibold text-slate-300">Evolutionary DNA Timeline</span>
              <button
                type="button"
                disabled={evolving}
                onClick={() => void handleEvolve(false)}
                className="text-[10.5px] text-cyan-400 hover:underline cursor-pointer"
              >
                Run Fast Rust Pass
              </button>
            </div>
            {evolutionLog.length === 0 ? (
              <div className="py-10 text-center text-[11.5px] text-slate-400">
                Click <strong className="text-emerald-400">Evolve</strong> to run DARWIN&apos;s first recorded Evolution Generation.
              </div>
            ) : (
              evolutionLog.map((ev) => (
                <div
                  key={ev.id}
                  className="p-3 rounded-xl border space-y-1.5"
                  style={{ backgroundColor: "rgba(15,23,42,0.65)", borderColor: "rgba(52,211,153,0.22)" }}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="px-2 py-0.5 rounded-md text-[10px] font-mono font-bold bg-emerald-500/15 text-emerald-300">
                      GEN {ev.generation} · {ev.engine_used}
                    </span>
                    <span className="text-[9.5px] font-mono text-slate-400">
                      {ev.created_at.slice(5, 16).replace("T", " ")}
                    </span>
                  </div>
                  <p className="text-[11.5px] text-slate-200 leading-relaxed">{ev.summary}</p>
                  <div className="flex flex-wrap gap-1.5 text-[10px] font-mono text-slate-400">
                    <span>+{ev.nodes_absorbed} stars</span>
                    <span>·</span>
                    <span className="text-cyan-300">+{ev.synapses_forged} synapses</span>
                    <span>·</span>
                    <span className="text-emerald-300">+{ev.syntheses_born} syntheses</span>
                    <span>·</span>
                    <span>{ev.stars_refined} refined</span>
                    <span>·</span>
                    <span>-{ev.synapses_pruned} pruned</span>
                  </div>
                </div>
              ))
            )}
          </div>
        )}
      </aside>
    </div>
  );
};
