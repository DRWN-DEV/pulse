import React, { useCallback, useEffect, useMemo, useState } from "react";
import {
  Bot,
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
  Plus,
  RefreshCw,
  Search,
  Send,
  ShieldAlert,
  Sparkles,
  Trash2,
  Unlink,
  X,
  Zap,
} from "lucide-react";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type { DarwinAskResponse, DarwinNode } from "../../types";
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
  } = usePulse();

  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);
  const [flyToNodeId, setFlyToNodeId] = useState<string | null>(null);
  const [rightMode, setRightMode] = useState<"jarvis" | "inspector" | "evolution">("jarvis");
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

  // J.A.R.V.I.S. Interactive Console state
  const [jarvisPrompt, setJarvisPrompt] = useState("");
  const [jarvisAsking, setJarvisAsking] = useState(false);
  const [jarvisResponse, setJarvisResponse] = useState<DarwinAskResponse | null>(null);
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

  const selectedNode: DarwinNode | null = useMemo(
    () => nodes.find((n) => n.id === selectedNodeId) ?? null,
    [nodes, selectedNodeId]
  );

  // Sync editor fields when user clicks a star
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
      setRightMode("jarvis");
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
          ? `Running DARWIN Evolution Generation ${(darwinGraph?.generation ?? 1) + 1} with AI Dream Synthesis...`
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
      pushToast(`Star "${star.title}" born in ${star.constellation_name}!`, "success");
    } catch (err) {
      pushToast(`Could not absorb thought: ${String(err)}`, "error");
    } finally {
      setAbsorbing(false);
    }
  };

  const handleAskJarvis = async (
    mode: "ask" | "briefing" | "connections" | "challenge" = "ask",
    customPrompt?: string,
    focusNodeId?: string
  ) => {
    const q = (customPrompt ?? jarvisPrompt).trim();
    if (mode === "ask" && !q) return;
    setRightMode("jarvis");
    setJarvisAsking(true);
    try {
      const res = await api.darwinAsk({
        question: q,
        mode,
        ai_engine: settings.ai_engine,
        focus_node_id: focusNodeId ?? null,
      });
      setJarvisResponse(res);
      setActivatedNodeIds(res.activated_node_ids);
      setActivatedEdgeIds(res.activated_edge_ids);
      if (res.activated_node_ids[0]) {
        setFlyToNodeId(res.activated_node_ids[0]);
      }
      if (!customPrompt) setJarvisPrompt("");
      await refreshDarwin();
    } catch (err) {
      pushToast(`DARWIN query failed: ${String(err)}`, "error");
    } finally {
      setJarvisAsking(false);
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
      pushToast("Star updated & synapses re-wired!", "success");
    } catch (err) {
      pushToast(`Update failed: ${String(err)}`, "error");
    } finally {
      setSavingStar(false);
    }
  };

  return (
    <div className="h-full w-full flex flex-col overflow-hidden" style={{ backgroundColor: "#040710" }}>
      {/* TOP COSMIC COMMAND BAR */}
      <div
        className="px-4 py-2.5 border-b flex flex-wrap items-center justify-between gap-2.5 shrink-0 z-20"
        style={{ backgroundColor: "rgba(9, 13, 24, 0.96)", borderColor: "rgba(148, 163, 184, 0.14)" }}
      >
        <div className="flex items-center gap-3 min-w-0">
          <div
            className="w-8 h-8 rounded-xl flex items-center justify-center shrink-0"
            style={{
              background: "linear-gradient(135deg, rgba(52,211,153,0.22), rgba(34,211,238,0.22))",
              border: "1px solid rgba(52,211,153,0.45)",
              color: "#34D399",
              boxShadow: "0 0 18px rgba(52, 211, 153, 0.22)",
            }}
          >
            <Dna className="w-4 h-4" />
          </div>
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <h1 className="text-[15px] font-bold tracking-wide text-slate-100">DARWIN</h1>
              <span className="px-2 py-0.5 rounded-full text-[10px] font-mono font-bold bg-emerald-500/15 text-emerald-300 border border-emerald-500/35">
                GEN {darwinGraph?.generation ?? 1}
              </span>
              <span className="hidden md:inline text-[11px] font-mono text-slate-400">
                {nodes.length} Stars · {darwinGraph?.total_synapses ?? 0} Synapses · {constellations.length} Constellations
              </span>
            </div>
            <p className="text-[10.5px] text-slate-400 truncate">
              Living Obsidian × J.A.R.V.I.S. Constellation Brain — absorbs everything across Pulse, forms synapses & evolves
            </p>
          </div>
        </div>

        <div className="flex items-center gap-1.5 flex-wrap">
          <select
            value={settings.ai_engine}
            onChange={(e) => void handleEngineChange(e.target.value)}
            className="h-8 px-2.5 rounded-xl border text-[11px] font-medium outline-none cursor-pointer bg-slate-950/90 text-slate-200"
            style={{ borderColor: "rgba(148, 163, 184, 0.2)" }}
            title="Select Local GPU or Cloud AI API for DARWIN Evolution & J.A.R.V.I.S. Reasoning"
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
            className="h-8 px-2.5 rounded-xl border text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer hover:bg-white/10 text-cyan-300"
            style={{ borderColor: "rgba(34,211,238,0.4)", backgroundColor: showAbsorbBar ? "rgba(34,211,238,0.16)" : "transparent" }}
          >
            <Plus className="w-3.5 h-3.5" />
            Absorb Thought
          </button>

          <button
            type="button"
            disabled={syncingEco}
            onClick={() => void handleAbsorbEcosystem()}
            className="h-8 px-2.5 rounded-xl border text-[11px] font-medium flex items-center gap-1.5 cursor-pointer hover:bg-white/10 text-slate-200 disabled:opacity-45"
            style={{ borderColor: "rgba(148,163,184,0.22)" }}
            title="Absorb all Notes, Trends, Goals, Tasks, Storyboards & Captions from Pulse into DARWIN"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${syncingEco ? "animate-spin text-cyan-400" : ""}`} />
            Sync Pulse
          </button>

          <button
            type="button"
            disabled={evolving}
            onClick={() => void handleEvolve(true)}
            className="h-8 px-3.5 rounded-xl text-[11.5px] font-bold flex items-center gap-1.5 cursor-pointer transition-all disabled:opacity-55"
            style={{
              background: "linear-gradient(135deg, #10B981, #06B6D4)",
              color: "#031518",
              boxShadow: "0 0 18px rgba(16, 185, 129, 0.28)",
            }}
            title="Run A-MEM Evolution Generation: absorb, link, prune weak synapses, update constellations & birth emergent AI Synthesis Superstars"
          >
            <Sparkles className={`w-3.5 h-3.5 ${evolving ? "animate-spin" : ""}`} />
            {evolving ? "Evolving..." : "Evolve Brain"}
          </button>
        </div>
      </div>

      {/* MAIN SPLIT WORKSPACE: 60FPS COSMIC CONSTELLATION CANVAS + RIGHT J.A.R.V.I.S./INSPECTOR PANEL */}
      <div className="flex-1 min-h-0 flex overflow-hidden relative">
        {/* LEFT CONSTELLATION CANVAS STAGE */}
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

          {/* FLOATING TOP-LEFT SEARCH & CONSTELLATION FILTER HUD */}
          <div className="absolute top-3 left-3 z-10 flex flex-col gap-2 max-w-[260px]">
            <div
              className="flex items-center gap-1.5 h-8 px-2.5 rounded-xl border backdrop-blur-md"
              style={{
                backgroundColor: "rgba(7, 11, 22, 0.84)",
                borderColor: "rgba(148, 163, 184, 0.2)",
              }}
            >
              <Search className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
              <input
                value={searchTerm}
                onChange={(e) => setSearchTerm(e.target.value)}
                placeholder="Search stars & concepts..."
                className="flex-1 min-w-0 bg-transparent text-[11.5px] text-slate-100 outline-none placeholder:text-slate-500"
              />
              {searchTerm && (
                <button type="button" onClick={() => setSearchTerm("")} className="text-slate-400 hover:text-white cursor-pointer">
                  <X className="w-3 h-3" />
                </button>
              )}
            </div>

            {/* Constellation Filter Pills */}
            {constellations.length > 0 && (
              <div
                className="p-2 rounded-xl border backdrop-blur-md space-y-1 max-h-[210px] overflow-y-auto"
                style={{
                  backgroundColor: "rgba(7, 11, 22, 0.78)",
                  borderColor: "rgba(148, 163, 184, 0.16)",
                }}
              >
                <div className="text-[9.5px] font-semibold uppercase tracking-wider text-slate-400 px-1">
                  Constellations ({constellations.length})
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
                  <span>All Galaxies</span>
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
                        style={{ backgroundColor: c.color, boxShadow: `0 0 6px ${c.color}` }}
                      />
                      <span className="truncate flex-1">{c.name}</span>
                      <span className="font-mono text-[10px] opacity-65 shrink-0">{c.star_count}</span>
                    </button>
                  );
                })}
              </div>
            )}

            {/* Archetype Filter Select */}
            <select
              value={kindFilter}
              onChange={(e) => setKindFilter(e.target.value)}
              className="h-7 px-2.5 rounded-xl border text-[10.5px] outline-none cursor-pointer backdrop-blur-md text-slate-200"
              style={{
                backgroundColor: "rgba(7, 11, 22, 0.84)",
                borderColor: "rgba(148, 163, 184, 0.18)",
              }}
            >
              <option value="all">All Archetypes</option>
              {Object.entries(DARWIN_KIND_COLORS).map(([k, m]) => (
                <option key={k} value={k}>
                  {m.label}
                </option>
              ))}
            </select>
          </div>

          {/* FLOATING INSTANT COSMIC ABSORB FORM */}
          {showAbsorbBar && (
            <form
              onSubmit={(e) => void handleAbsorbThought(e)}
              className="absolute top-3 left-1/2 -translate-x-1/2 z-20 w-[min(480px,92%)] p-3.5 rounded-2xl border backdrop-blur-xl shadow-2xl space-y-2.5"
              style={{
                backgroundColor: "rgba(9, 14, 28, 0.94)",
                borderColor: "rgba(34, 211, 238, 0.42)",
              }}
            >
              <div className="flex items-center justify-between">
                <span className="text-[12px] font-bold text-cyan-300 flex items-center gap-1.5">
                  <Sparkles className="w-3.5 h-3.5" />
                  Absorb New Knowledge Star into DARWIN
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

        {/* RIGHT COGNITIVE SIDEBAR: J.A.R.V.I.S. CONSOLE | OBSIDIAN STAR INSPECTOR | EVOLUTION DNA */}
        <aside
          className="w-[440px] shrink-0 h-full border-l flex flex-col overflow-hidden"
          style={{
            backgroundColor: "rgba(10, 14, 26, 0.98)",
            borderColor: "rgba(148, 163, 184, 0.14)",
          }}
        >
          {/* Mode Switcher Tabs */}
          <div
            className="p-2 border-b flex items-center gap-1 shrink-0"
            style={{ borderColor: "rgba(148, 163, 184, 0.14)" }}
          >
            {(
              [
                { id: "jarvis", label: "J.A.R.V.I.S. Ask", icon: <Bot className="w-3.5 h-3.5" /> },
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

          {/* PANEL 1: J.A.R.V.I.S. INTERACTIVE GRAPH-RAG CONSOLE */}
          {rightMode === "jarvis" && (
            <div className="flex-1 min-h-0 flex flex-col overflow-hidden">
              {/* Proactive J.A.R.V.I.S. Directives */}
              <div className="p-3 border-b space-y-2 shrink-0" style={{ borderColor: "rgba(148,163,184,0.12)" }}>
                <div className="text-[10px] font-semibold uppercase tracking-wider text-slate-400">
                  J.A.R.V.I.S. Proactive Directives (Graph-RAG)
                </div>
                <div className="grid grid-cols-3 gap-1.5">
                  <button
                    type="button"
                    disabled={jarvisAsking}
                    onClick={() => void handleAskJarvis("briefing")}
                    className="p-2 rounded-xl border text-left hover:border-emerald-400/50 cursor-pointer transition-colors"
                    style={{ backgroundColor: "rgba(16,185,129,0.08)", borderColor: "rgba(16,185,129,0.28)" }}
                  >
                    <Zap className="w-3.5 h-3.5 text-emerald-400 mb-1" />
                    <div className="text-[10.5px] font-semibold text-slate-100">Daily Brief</div>
                  </button>
                  <button
                    type="button"
                    disabled={jarvisAsking}
                    onClick={() => void handleAskJarvis("connections")}
                    className="p-2 rounded-xl border text-left hover:border-cyan-400/50 cursor-pointer transition-colors"
                    style={{ backgroundColor: "rgba(6,182,212,0.08)", borderColor: "rgba(6,182,212,0.28)" }}
                  >
                    <Link2 className="w-3.5 h-3.5 text-cyan-400 mb-1" />
                    <div className="text-[10.5px] font-semibold text-slate-100">Hidden Links</div>
                  </button>
                  <button
                    type="button"
                    disabled={jarvisAsking}
                    onClick={() => void handleAskJarvis("challenge")}
                    className="p-2 rounded-xl border text-left hover:border-rose-400/50 cursor-pointer transition-colors"
                    style={{ backgroundColor: "rgba(244,63,94,0.08)", borderColor: "rgba(244,63,94,0.28)" }}
                  >
                    <ShieldAlert className="w-3.5 h-3.5 text-rose-400 mb-1" />
                    <div className="text-[10.5px] font-semibold text-slate-100">Blindspots</div>
                  </button>
                </div>
              </div>

              {/* Response Stage */}
              <div className="flex-1 overflow-y-auto p-3.5 space-y-3">
                {jarvisAsking ? (
                  <div className="py-12 text-center space-y-3">
                    <div className="w-10 h-10 rounded-full mx-auto border-2 border-emerald-400 border-t-transparent animate-spin" />
                    <div className="text-[12px] font-medium text-emerald-300">
                      Traversing Constellation Synapses & Synthesizing...
                    </div>
                  </div>
                ) : !jarvisResponse ? (
                  <div className="py-8 text-center space-y-3">
                    <div className="w-12 h-12 rounded-2xl mx-auto flex items-center justify-center bg-emerald-500/12 text-emerald-400 border border-emerald-500/25">
                      <Brain className="w-6 h-6" />
                    </div>
                    <div className="space-y-1.5 px-3">
                      <div className="text-[13.5px] font-bold text-slate-100">DARWIN Is Listening</div>
                      <p className="text-[11.5px] leading-relaxed text-slate-400">
                        Ask anything across your entire absorbed universe — Notes, Breakout Trends, Goals, Tasks, Storyboards & Past Thoughts. DARWIN traverses 2-hop synapses, lights up the recalled constellation pathway live on screen, and adapts via Hebbian reinforcement.
                      </p>
                    </div>
                  </div>
                ) : (
                  <div className="space-y-3">
                    <div className="flex items-center justify-between text-[10px] font-mono text-emerald-400">
                      <span className="flex items-center gap-1">
                        <Cpu className="w-3 h-3" />
                        {jarvisResponse.engine_used}
                      </span>
                      <span>
                        {jarvisResponse.activated_node_ids.length} stars · {jarvisResponse.activated_edge_ids.length} synapses lit
                      </span>
                    </div>

                    <div
                      className="p-3.5 rounded-2xl border text-[12px] leading-relaxed text-slate-100"
                      style={{ backgroundColor: "rgba(15, 23, 42, 0.72)", borderColor: "rgba(52, 211, 153, 0.28)" }}
                    >
                      <MarkdownRenderer content={jarvisResponse.answer} />
                    </div>

                    {/* Cited Activated Stars (Click to fly-to on Canvas!) */}
                    {jarvisResponse.cited_nodes.length > 0 && (
                      <div className="space-y-1.5">
                        <div className="text-[10px] font-semibold uppercase tracking-wider text-slate-400">
                          Activated Neural Pathway (Click to Inspect)
                        </div>
                        <div className="flex flex-wrap gap-1.5">
                          {jarvisResponse.cited_nodes.slice(0, 10).map((cn) => {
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

                    {/* Recursive Self-Evolution Actions */}
                    <div className="grid grid-cols-2 gap-1.5 pt-1">
                      <button
                        type="button"
                        onClick={async () => {
                          const star = await api.darwinAbsorbThought({
                            title: jarvisResponse.suggested_synthesis_title,
                            content: jarvisResponse.answer,
                            kind: "synthesis",
                          });
                          await refreshDarwin();
                          setSelectedNodeId(star.id);
                          setFlyToNodeId(star.id);
                          pushToast("DARWIN absorbed its own synthesis as a permanent Superstar!", "success");
                        }}
                        className="flex items-center justify-center gap-1.5 py-1.5 px-2 rounded-xl border text-[10.5px] font-semibold cursor-pointer"
                        style={{
                          backgroundColor: "rgba(52,211,153,0.14)",
                          borderColor: "rgba(52,211,153,0.38)",
                          color: "#34D399",
                        }}
                      >
                        <Sparkles className="w-3 h-3" />
                        Absorb as Superstar
                      </button>
                      <button
                        type="button"
                        onClick={async () => {
                          await api.createNote({
                            title: jarvisResponse.suggested_synthesis_title,
                            content_md: jarvisResponse.answer,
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
                  </div>
                )}
              </div>

              {/* Ask Composer */}
              <form
                onSubmit={(e) => {
                  e.preventDefault();
                  void handleAskJarvis("ask");
                }}
                className="p-3 border-t flex items-end gap-2 shrink-0"
                style={{ borderColor: "rgba(148, 163, 184, 0.14)", backgroundColor: "rgba(6, 9, 18, 0.9)" }}
              >
                <AutoGrowTextarea
                  minRows={1}
                  maxHeight={140}
                  value={jarvisPrompt}
                  onChange={(e) => setJarvisPrompt(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && !e.shiftKey) {
                      e.preventDefault();
                      void handleAskJarvis("ask");
                    }
                  }}
                  placeholder="Ask DARWIN across all absorbed knowledge... (Enter to send)"
                  className="flex-1 p-2.5 rounded-xl border text-[12px] bg-slate-950/90 text-slate-100 outline-none placeholder:text-slate-500"
                  style={{ borderColor: "rgba(148, 163, 184, 0.22)" }}
                />
                <button
                  type="submit"
                  disabled={jarvisAsking || !jarvisPrompt.trim()}
                  className="h-9 px-3 rounded-xl font-semibold flex items-center justify-center cursor-pointer disabled:opacity-40 shrink-0"
                  style={{ backgroundColor: "#10B981", color: "#031712" }}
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
                  Click any star in the Constellation Galaxy to inspect, edit Markdown & `[[wikilinks]]`, or traverse its synapses.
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
                        A-MEM Evolved Synthesis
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
                          void handleAskJarvis(
                            "ask",
                            `Analyze "${selectedNode.title}" in the context of its connected stars in my Constellation Brain. What non-obvious opportunities, risks, or next actions emerge?`,
                            selectedNode.id
                          )
                        }
                        className="px-3 py-1.5 rounded-xl border text-[11px] font-semibold text-emerald-300 hover:bg-emerald-500/15 cursor-pointer flex items-center gap-1"
                        style={{ borderColor: "rgba(52,211,153,0.4)" }}
                      >
                        <Bot className="w-3.5 h-3.5" />
                        Ask J.A.R.V.I.S.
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
                        No synapses yet — click <strong>Evolve Brain</strong> or link a star above!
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
                <span className="text-[11px] font-semibold text-slate-300">Evolutionary Timeline</span>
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
                  Click <strong className="text-emerald-400">Evolve Brain</strong> to run DARWIN&apos;s first recorded Evolution Generation.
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
    </div>
  );
};
