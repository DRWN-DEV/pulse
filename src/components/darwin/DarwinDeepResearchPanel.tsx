import React, { useEffect, useState } from "react";
import { motion } from "motion/react";
import {
  BookOpen,
  Clapperboard,
  Compass,
  ExternalLink,
  Globe,
  PlugZap,
  Radar,
  RefreshCw,
  Search,
  Sparkles,
  Trash2,
  Zap,
} from "lucide-react";
import { springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import type {
  DeepResearchProgressEvent,
  DeepResearchRun,
  OpenClawStatus,
} from "../../types";
import { MarkdownRenderer } from "../common/MarkdownRenderer";
import { BorderBeam, BorderGlow, GlareHover, HyperText, MagicCard } from "../fx";

interface DarwinDeepResearchPanelProps {
  initialQuery?: string;
  externalTrigger?: {
    query?: string;
    runId?: string;
    running?: boolean;
    autoRun?: boolean;
    nonce: number;
  } | null;
  defaultAiEngine?: string;
  onIsolateStar: (nodeId: string) => void;
  onOpenBrowserUrl: (url: string) => void;
  onRefreshDarwin: () => Promise<void>;
  onToast: (msg: string, tone?: "info" | "success" | "warning" | "error") => void;
}

const DEPTH_OPTIONS = [
  { id: "quick" as const, label: "Quick", sub: "2 vectors · ~4 sources" },
  { id: "standard" as const, label: "Standard", sub: "3 vectors · ~7 sources" },
  { id: "deep" as const, label: "Deep", sub: "5 vectors · ~10 sources" },
];

const ENGINE_OPTIONS = [
  { id: "auto", label: "Auto (Local GPU → Cloud API)" },
  { id: "local", label: "Local GPU" },
  { id: "gemini", label: "Gemini API" },
  { id: "anthropic", label: "Claude API" },
  { id: "openai", label: "OpenAI API" },
  { id: "openrouter", label: "OpenRouter" },
  { id: "deepseek", label: "DeepSeek" },
  { id: "groq", label: "Groq" },
  { id: "ollama", label: "Ollama" },
  { id: "custom", label: "Custom / vLLM" },
];

const DOMAIN_OPTIONS = [
  "Deep Research",
  "Trends & Signals",
  "Strategy & Goals",
  "Engineering & Code",
  "Creative Studio",
];

export const DarwinDeepResearchPanel: React.FC<DarwinDeepResearchPanelProps> = ({
  initialQuery = "",
  externalTrigger = null,
  defaultAiEngine = "auto",
  onIsolateStar,
  onOpenBrowserUrl,
  onRefreshDarwin,
  onToast,
}) => {
  const [query, setQuery] = useState(initialQuery);
  const [depth, setDepth] = useState<"quick" | "standard" | "deep">("standard");
  const [aiEngine, setAiEngine] = useState(defaultAiEngine);
  const [researchMode, setResearchMode] = useState<"auto" | "native" | "openclaw">("auto");
  const [domain, setDomain] = useState("Deep Research");
  const [absorbDarwin, setAbsorbDarwin] = useState(true);
  const [running, setRunning] = useState(false);
  const [externalRunning, setExternalRunning] = useState(false);
  const [progress, setProgress] = useState<DeepResearchProgressEvent | null>(null);
  const [runs, setRuns] = useState<DeepResearchRun[]>([]);
  const [selectedRunId, setSelectedRunId] = useState<string | null>(null);
  const [ocStatus, setOcStatus] = useState<OpenClawStatus | null>(null);
  const [connectingOc, setConnectingOc] = useState(false);
  const [liveBrowseNews, setLiveBrowseNews] = useState(false);
  const [makingKit, setMakingKit] = useState(false);
  const lastHandledNonceRef = React.useRef<number>(0);

  useEffect(() => {
    if (initialQuery && initialQuery.trim()) {
      setQuery(initialQuery);
    }
  }, [initialQuery]);

  const loadHistory = async (preferRunId?: string) => {
    try {
      const list = await api.darwinListResearchRuns(25);
      setRuns(list);
      if (preferRunId) {
        setSelectedRunId(preferRunId);
      } else if (!selectedRunId && list.length > 0) {
        setSelectedRunId(list[0].id);
      }
    } catch {
      // ignore initial load race
    }
  };

  useEffect(() => {
    void loadHistory();
    void api
      .darwinOpenClawStatus()
      .then(setOcStatus)
      .catch(() => null);

    let unlistenProg: (() => void) | null = null;
    let unlistenUpd: (() => void) | null = null;
    void api
      .onEvent<DeepResearchProgressEvent>("pulse://research-progress", (ev) => {
        setProgress(ev);
        if (ev.percent >= 100) {
          setExternalRunning(false);
        } else {
          setExternalRunning(true);
        }
      })
      .then((fn) => {
        unlistenProg = fn;
      });
    void api
      .onEvent("pulse://research-updated", () => {
        setExternalRunning(false);
        void loadHistory();
      })
      .then((fn) => {
        unlistenUpd = fn;
      });

    return () => {
      unlistenProg?.();
      unlistenUpd?.();
    };
  }, []);

  const executeResearchQuery = async (rawTopic: string) => {
    const clean = rawTopic.trim();
    if (!clean || running) return;
    setRunning(true);
    setProgress({
      query: clean,
      stage: "planning",
      percent: 8,
      detail: "Booting DARWIN Strategic Deep Research Engine...",
      sources_found: 0,
    });
    try {
      const run = liveBrowseNews
        ? (
            await api.darwinNocaBrowseGather({
              topic: clean,
              focus: "news_content",
              openLiveBrowser: true,
              aiEngine,
              depth,
              absorbDarwin,
              createContentKit: false,
            })
          ).run
        : await api.darwinRunDeepResearch({
            query: clean,
            depth,
            ai_engine: aiEngine,
            research_mode: researchMode,
            absorb_darwin: absorbDarwin,
            domain,
          });
      await loadHistory(run.id);
      setSelectedRunId(run.id);
      if (absorbDarwin) {
        await onRefreshDarwin();
      }
      onToast(
        `${liveBrowseNews ? "Live NOCA News & Content Intel" : "Deep Research"} complete: ${run.sources.length} sources synthesized${
          run.absorbed_node_ids.length > 0
            ? ` & ${run.absorbed_node_ids.length} stars absorbed into DARWIN!`
            : "!"
        }`,
        "success"
      );
    } catch (err) {
      onToast(`Deep Research error: ${String(err)}`, "error");
    } finally {
      setRunning(false);
    }
  };

  useEffect(() => {
    if (!externalTrigger || externalTrigger.nonce === lastHandledNonceRef.current) return;
    lastHandledNonceRef.current = externalTrigger.nonce;
    if (externalTrigger.query && externalTrigger.query.trim()) {
      setQuery(externalTrigger.query);
    }
    if (externalTrigger.running === true) {
      setExternalRunning(true);
      setProgress((prev) =>
        prev ?? {
          query: externalTrigger.query ?? "",
          stage: "planning",
          percent: 10,
          detail: `DARWIN started live Deep Research on "${externalTrigger.query ?? "topic"}"...`,
          sources_found: 0,
        }
      );
    } else if (externalTrigger.running === false) {
      setExternalRunning(false);
      void loadHistory(externalTrigger.runId);
    }
    if (externalTrigger.runId) {
      setSelectedRunId(externalTrigger.runId);
    }
    if (externalTrigger.autoRun && externalTrigger.query && externalTrigger.query.trim() && !running) {
      void executeResearchQuery(externalTrigger.query);
    }
  }, [externalTrigger]);

  const handleRunResearch = async (e?: React.FormEvent) => {
    e?.preventDefault();
    await executeResearchQuery(query);
  };

  const handleTurnIntoContentKit = async (runId: string, topicTitle: string) => {
    setMakingKit(true);
    try {
      const kit = await api.darwinCreateContentKit({
        runId,
        topic: topicTitle,
        platforms: ["tiktok", "youtube", "x"],
      });
      onToast(
        `Content Kit staged: Storyboard (${String(kit.cards_created ?? 5)} connected scenes) + ${String(kit.drafts_created ?? 3)} Caption Drafts!`,
        "success"
      );
    } catch (err) {
      onToast(`Failed to create Content Kit: ${String(err)}`, "error");
    } finally {
      setMakingKit(false);
    }
  };

  const handleConnectOpenClaw = async () => {
    setConnectingOc(true);
    try {
      await api.darwinConnectOpenClawMcp();
      const st = await api.darwinOpenClawStatus();
      setOcStatus(st);
      onToast(
        st.cli_detected
          ? "Connected OpenClaw MCP (`openclaw mcp serve`) to Pulse MCP Hub!"
          : "Registered OpenClaw MCP Gateway in Pulse Hub — install `openclaw` CLI anytime to activate skills.",
        "success"
      );
    } catch (err) {
      onToast(`OpenClaw MCP registration failed: ${String(err)}`, "error");
    } finally {
      setConnectingOc(false);
    }
  };

  const activeRun = runs.find((r) => r.id === selectedRunId) ?? runs[0] ?? null;

  return (
    <div className="h-full w-full flex flex-col overflow-hidden bg-[#030712]">
      {/* RESEARCH COMMAND LAUNCHER */}
      <form
        onSubmit={(e) => void handleRunResearch(e)}
        className="px-4 py-3.5 border-b border-cyan-500/18 bg-slate-950/75 space-y-2.5 shrink-0"
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <div className="w-7 h-7 rounded-xl bg-cyan-500/15 border border-cyan-400/35 flex items-center justify-center text-cyan-300">
              <Globe className="w-4 h-4" />
            </div>
            <div>
              <div className="text-[12.5px] font-bold text-slate-100 flex items-center gap-2">
                <HyperText as="span" duration={420}>
                  DARWIN Deep Research
                </HyperText>
                <span className="text-cyan-400/75 font-mono text-[10.5px] font-semibold">
                  · OpenClaw + Native Rust Engine
                </span>
              </div>
              <div className="text-[10px] text-slate-400">
                Strategic multi-vector search (Web · arXiv · GitHub · Hacker News · Wikipedia · OpenClaw) → Local GPU / Cloud API Synthesis → 3D Constellation Absorption
              </div>
            </div>
          </div>

          {/* OpenClaw Live Bridge Badge */}
          <div className="flex items-center gap-1.5">
            <span
              className="px-2 py-1 rounded-lg border text-[10px] font-mono flex items-center gap-1.5"
              style={{
                backgroundColor:
                  ocStatus?.cli_detected || ocStatus?.gateway_reachable
                    ? "rgba(52, 211, 153, 0.14)"
                    : "rgba(34, 211, 238, 0.1)",
                borderColor:
                  ocStatus?.cli_detected || ocStatus?.gateway_reachable
                    ? "rgba(52, 211, 153, 0.4)"
                    : "rgba(34, 211, 238, 0.28)",
                color:
                  ocStatus?.cli_detected || ocStatus?.gateway_reachable ? "#34D399" : "#67E8F9",
              }}
              title={
                ocStatus?.cli_detected
                  ? `OpenClaw CLI detected (${ocStatus.cli_version ?? ocStatus.cli_path})`
                  : "OpenClaw CLI not installed locally — Native Rust multi-source research engine is active & ready"
              }
            >
              <Zap className="w-3 h-3" />
              {ocStatus?.cli_detected
                ? "OpenClaw CLI Live"
                : ocStatus?.gateway_reachable
                  ? "OpenClaw Gateway Live"
                  : "Native Engine Ready · OpenClaw Bridge Armed"}
            </span>
            <button
              type="button"
              data-noca-label="Connect OpenClaw MCP"
              disabled={connectingOc}
              onClick={() => void handleConnectOpenClaw()}
              className="h-7 px-2.5 rounded-lg border border-cyan-400/35 bg-cyan-500/12 text-cyan-200 text-[10.5px] font-semibold flex items-center gap-1 cursor-pointer hover:bg-cyan-500/22 disabled:opacity-50"
            >
              <PlugZap className="w-3 h-3" />
              {ocStatus?.mcp_connected ? "OpenClaw MCP Linked" : "Link OpenClaw MCP"}
            </button>
          </div>
        </div>

        {/* Search Input + Launch CTA */}
        <div className="flex items-center gap-2">
          <div className="flex-1 flex items-center gap-2 h-10 px-3 rounded-xl border border-cyan-400/30 bg-slate-950/90 focus-within:border-cyan-400/70">
            <Search className="w-4 h-4 text-cyan-400 shrink-0" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Ask DARWIN to deeply research any topic, competitor, paper, stack, or trend..."
              className="flex-1 bg-transparent text-[12.5px] text-slate-100 outline-none placeholder:text-slate-500"
            />
          </div>
          <GlareHover
            borderRadius="12px"
            glareColor="#a5f3fc"
            glareOpacity={0.38}
            variant="streak"
          >
            <button
              type="submit"
              data-noca-label="Launch Deep Research"
              disabled={running || !query.trim()}
              className="holo-cta h-10 px-4 rounded-xl text-[12px] font-bold flex items-center gap-1.5 cursor-pointer disabled:opacity-45 shrink-0"
            >
              <RefreshCw className={`w-3.5 h-3.5 ${running ? "animate-spin" : ""}`} />
              {running ? "Researching..." : "Deep Research"}
            </button>
          </GlareHover>
        </div>

        {/* Strategy Options Strip */}
        <div className="flex flex-wrap items-center gap-2 text-[10.5px]">
          <div className="inline-flex items-center rounded-xl border border-slate-800 bg-slate-950/80 p-0.5">
            {DEPTH_OPTIONS.map((opt) => (
              <button
                key={opt.id}
                type="button"
                onClick={() => setDepth(opt.id)}
                className={`px-2.5 py-1 rounded-lg font-semibold cursor-pointer transition-colors ${
                  depth === opt.id
                    ? "bg-cyan-500/20 text-cyan-200"
                    : "text-slate-400 hover:text-slate-200"
                }`}
                title={opt.sub}
              >
                {opt.label}
              </button>
            ))}
          </div>

          <select
            value={aiEngine}
            onChange={(e) => setAiEngine(e.target.value)}
            className="h-7 px-2 rounded-lg border border-slate-800 bg-slate-950 text-slate-200 outline-none cursor-pointer"
            title="AI Engine for Query Planning & Synthesis (Local GPU or Cloud API Key)"
          >
            {ENGINE_OPTIONS.map((e) => (
              <option key={e.id} value={e.id}>
                {e.label}
              </option>
            ))}
          </select>

          <select
            value={researchMode}
            onChange={(e) => setResearchMode(e.target.value as typeof researchMode)}
            className="h-7 px-2 rounded-lg border border-slate-800 bg-slate-950 text-slate-200 outline-none cursor-pointer"
          >
            <option value="auto">Mode: Auto (OpenClaw + Native)</option>
            <option value="native">Mode: Native Rust Web Only</option>
            <option value="openclaw">Mode: OpenClaw Priority</option>
          </select>

          <select
            value={domain}
            onChange={(e) => setDomain(e.target.value)}
            className="h-7 px-2 rounded-lg border border-slate-800 bg-slate-950 text-slate-200 outline-none cursor-pointer"
          >
            {DOMAIN_OPTIONS.map((d) => (
              <option key={d} value={d}>
                Vault: {d}
              </option>
            ))}
          </select>

          <label className="inline-flex items-center gap-1.5 text-cyan-200 cursor-pointer">
            <input
              type="checkbox"
              checked={liveBrowseNews}
              onChange={(e) => setLiveBrowseNews(e.target.checked)}
              className="accent-cyan-400"
            />
            <Radar className="w-3 h-3 text-cyan-400" />
            Live NOCA Browse + News &amp; Viral Hooks
          </label>

          <label className="inline-flex items-center gap-1.5 text-slate-300 cursor-pointer ml-auto">
            <input
              type="checkbox"
              checked={absorbDarwin}
              onChange={(e) => setAbsorbDarwin(e.target.checked)}
              className="accent-emerald-400"
            />
            Absorb dossier & sources into DARWIN 3D
          </label>
        </div>

        {/* Live Research Progress Bar (shows for BOTH UI clicks and AI/Voice-triggered Deep Research!) */}
        {(running || externalRunning) && progress && (
          <motion.div
            initial={{ opacity: 0, y: -4 }}
            animate={{ opacity: 1, y: 0 }}
            transition={springs.snappy}
            className="relative overflow-hidden p-2.5 rounded-xl border border-cyan-400/35 bg-cyan-950/30 space-y-1.5"
          >
            <BorderBeam size={120} duration={4.5} colorFrom="#22d3ee" colorTo="#34d399" />
            <div className="flex items-center justify-between text-[11px]">
              <span className="text-cyan-200 font-semibold flex items-center gap-1.5">
                <Sparkles className="w-3.5 h-3.5 text-cyan-400 animate-pulse" />
                {progress.detail}
              </span>
              <span className="font-mono text-cyan-300">
                {progress.percent}% · {progress.sources_found} sources
              </span>
            </div>
            <div className="h-1.5 rounded-full bg-slate-900 overflow-hidden">
              <div
                className="h-full bg-gradient-to-r from-cyan-400 via-teal-400 to-emerald-400 transition-all duration-300"
                style={{ width: `${Math.max(8, progress.percent)}%` }}
              />
            </div>
          </motion.div>
        )}
      </form>

      {/* BODY: SAVED RESEARCH RUNS + DOSSIER READER */}
      <div className="flex-1 min-h-0 flex overflow-hidden">
        {/* Left Sidebar: Saved Dossiers */}
        <aside className="w-60 shrink-0 border-r border-cyan-500/15 bg-slate-950/50 overflow-y-auto p-2 space-y-1.5">
          <div className="px-2 py-1 text-[9.5px] font-bold uppercase tracking-wider text-slate-500">
            Research Dossiers ({runs.length})
          </div>
          {runs.length === 0 ? (
            <div className="p-3 text-[11px] text-slate-500 leading-relaxed">
              No deep research dossiers yet. Launch a query above — DARWIN will strategically search the web, extract citations, synthesize a grounded report, and absorb it into your 3D Constellation.
            </div>
          ) : (
            runs.map((r) => {
              const active = activeRun?.id === r.id;
              return (
                <div
                  key={r.id}
                  onClick={() => setSelectedRunId(r.id)}
                  className={`p-2.5 rounded-xl border cursor-pointer transition-all ${
                    active
                      ? "bg-cyan-500/16 border-cyan-400/40"
                      : "bg-slate-950/60 border-slate-800/80 hover:border-cyan-500/30"
                  }`}
                >
                  <div className="flex items-start justify-between gap-1">
                    <div className="text-[11.5px] font-semibold text-slate-100 line-clamp-2">
                      {r.query}
                    </div>
                    <button
                      type="button"
                      onClick={async (e) => {
                        e.stopPropagation();
                        await api.darwinDeleteResearchRun(r.id);
                        await loadHistory();
                      }}
                      className="text-slate-500 hover:text-rose-400 cursor-pointer shrink-0"
                    >
                      <Trash2 className="w-3 h-3" />
                    </button>
                  </div>
                  <div className="mt-1 flex items-center gap-1.5 text-[9.5px] font-mono text-slate-400 flex-wrap">
                    <span className="text-cyan-300">{r.sources.length} src</span>
                    <span>·</span>
                    <span>{r.depth}</span>
                    {r.openclaw_used && <span className="text-emerald-300">· OpenClaw</span>}
                  </div>
                </div>
              );
            })
          )}
        </aside>

        {/* Right Dossier Reader */}
        <div className="flex-1 min-w-0 overflow-y-auto p-5 space-y-4">
          {!activeRun ? (
            <div className="h-full flex flex-col items-center justify-center text-center gap-3 text-slate-400 max-w-md mx-auto">
              <BookOpen className="w-10 h-10 text-cyan-400/60" />
              <div className="text-[15px] font-bold text-slate-200">
                Strategic Deep Research Ready
              </div>
              <p className="text-[12px] leading-relaxed">
                Enter any question above (or tell DARWIN via chat/voice: <em>&ldquo;Do deep research on local NVFP4 inference&rdquo;</em>). DARWIN decomposes it strategically, crawls web, arXiv, GitHub, HN, Wikipedia & OpenClaw skills, synthesizes verified citations, and wires everything into your 3D Constellation.
              </p>
            </div>
          ) : (
            <>
              <div className="flex flex-wrap items-start justify-between gap-3 pb-3 border-b border-cyan-500/15">
                <div className="space-y-1 min-w-0 flex-1">
                  <div className="flex items-center gap-2 flex-wrap text-[10px] font-mono">
                    <span className="px-2 py-0.5 rounded bg-cyan-500/15 text-cyan-300 border border-cyan-400/30 uppercase">
                      {activeRun.depth} research
                    </span>
                    <span className="px-2 py-0.5 rounded bg-emerald-500/15 text-emerald-300 border border-emerald-400/30">
                      Engine: {activeRun.engine_used}
                    </span>
                    {activeRun.openclaw_used && (
                      <span className="px-2 py-0.5 rounded bg-violet-500/15 text-violet-300 border border-violet-400/30">
                        OpenClaw Agent Verified
                      </span>
                    )}
                    <span className="text-slate-400">
                      {(activeRun.duration_ms / 1000).toFixed(1)}s · {activeRun.sources.length} sources · {activeRun.absorbed_node_ids.length} stars absorbed
                    </span>
                  </div>
                  <h2 className="text-[17px] font-bold text-slate-100">{activeRun.query}</h2>
                </div>

                <div className="flex items-center gap-2 shrink-0 flex-wrap">
                  <button
                    type="button"
                    disabled={makingKit}
                    onClick={() => void handleTurnIntoContentKit(activeRun.id, activeRun.query)}
                    className="h-8 px-3 rounded-xl border border-emerald-400/40 bg-emerald-500/15 text-emerald-200 hover:bg-emerald-500/25 text-[11px] font-bold flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
                    title="Turn this dossier into a connected 5-scene Storyboard + TikTok/YouTube/X Caption Drafts"
                  >
                    <Clapperboard className="w-3.5 h-3.5" />
                    {makingKit ? "Building Kit..." : "→ Storyboard + Drafts"}
                  </button>

                  {activeRun.master_node_id && (
                    <GlareHover
                      borderRadius="12px"
                      glareColor="#a5f3fc"
                      glareOpacity={0.35}
                      variant="streak"
                      className="shrink-0"
                    >
                      <button
                        type="button"
                        onClick={() => onIsolateStar(activeRun.master_node_id!)}
                        className="holo-cta h-8 px-3 rounded-xl text-[11px] font-bold flex items-center gap-1.5 cursor-pointer"
                      >
                        <Compass className="w-3.5 h-3.5" />
                        Isolate Research Cluster in 3D
                      </button>
                    </GlareHover>
                  )}
                </div>
              </div>

              {/* Sub-Queries Used */}
              {activeRun.sub_queries.length > 0 && (
                <div className="flex items-center gap-1.5 flex-wrap">
                  <span className="text-[10px] font-mono uppercase text-slate-500">Vectors:</span>
                  {activeRun.sub_queries.map((sq) => (
                    <span
                      key={sq}
                      className="px-2 py-0.5 rounded-lg bg-slate-900 border border-slate-800 text-[10.5px] text-cyan-200/85"
                    >
                      {sq}
                    </span>
                  ))}
                </div>
              )}

              {/* Synthesized Intelligence Report with Official React Bits BorderGlow */}
              <BorderGlow
                borderRadius={16}
                glowColor="188 94 56"
                colors={["#22d3ee", "#2dd4bf", "#10b981"]}
                backgroundColor="rgba(2, 10, 22, 0.84)"
                glowIntensity={0.62}
                animated
                contentClassName="p-4 text-[12.5px] leading-relaxed text-slate-200"
              >
                <MarkdownRenderer content={activeRun.report_md} />
              </BorderGlow>

              {/* Verified Source Citations Grid */}
              <div className="space-y-2">
                <div className="text-[11px] font-bold uppercase tracking-wider text-cyan-300">
                  Verified Evidence Sources ({activeRun.sources.length})
                </div>
                <div className="grid grid-cols-1 md:grid-cols-2 gap-2.5">
                  {activeRun.sources.map((src, idx) => (
                    <MagicCard
                      key={`${src.url}-${idx}`}
                      gradientFrom="#22d3ee"
                      gradientTo="#10b981"
                      gradientColor="rgba(34, 211, 238, 0.12)"
                      surfaceBg="rgba(2, 6, 23, 0.78)"
                      borderBase="rgba(34, 211, 238, 0.18)"
                      className="rounded-xl"
                      innerClassName="p-3 space-y-1.5"
                    >
                      <div className="flex items-start justify-between gap-2">
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-1.5 text-[9.5px] font-mono">
                            <span className="px-1.5 py-0.5 rounded bg-cyan-500/15 text-cyan-300">
                              [{idx + 1}] {src.provider}
                            </span>
                            <span className="text-emerald-400">
                              {Math.round(src.relevance_score * 100)}% match
                            </span>
                          </div>
                          <div className="text-[12px] font-semibold text-slate-100 mt-1 line-clamp-2">
                            {src.title}
                          </div>
                        </div>
                        <button
                          type="button"
                          onClick={() => onOpenBrowserUrl(src.url)}
                          className="p-1.5 rounded-lg border border-slate-800 hover:border-cyan-400/40 text-cyan-300 cursor-pointer shrink-0"
                          title="Open in Pulse Browser"
                        >
                          <ExternalLink className="w-3.5 h-3.5" />
                        </button>
                      </div>
                      <p className="text-[11px] text-slate-400 line-clamp-3 leading-relaxed">
                        {src.extracted_text || src.snippet}
                      </p>
                      <div className="text-[9.5px] font-mono text-slate-500 truncate">
                        {src.url}
                      </div>
                    </MagicCard>
                  ))}
                </div>
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
};
