import React, { useMemo, useState } from "react";
import {
  Activity,
  Bot,
  Brain,
  Check,
  Clock,
  ExternalLink,
  FilePenLine,
  Flame,
  Globe,
  Layers,
  ListTodo,
  Plus,
  Radar,
  Radio,
  RefreshCw,
  Search,
  Sparkles,
  Trash2,
  TrendingUp,
  Workflow,
  X,
  Zap,
} from "lucide-react";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type { TrendCluster, TrendSettings, TrendSource } from "../../types";

const CATEGORIES = [
  { id: "all", label: "All Trends" },
  { id: "ai_tech", label: "AI & Tech" },
  { id: "viral_creator", label: "Viral & Creator" },
  { id: "dev_oss", label: "Dev & OSS" },
  { id: "business", label: "Business & Launches" },
  { id: "news", label: "World & Tech News" },
  { id: "custom", label: "Custom Watchlist" },
];

const SOURCE_TYPES = [
  { id: "rss_atom", label: "RSS / Atom / YouTube / Google News", placeholder: "https://news.google.com/rss/search?q=your+niche" },
  { id: "reddit_json", label: "Reddit Subreddit (JSON)", placeholder: "technology (without r/)" },
  { id: "hackernews_api", label: "Hacker News API", placeholder: "front_page or topic e.g. AI agents" },
  { id: "github_trending", label: "GitHub Rising Repos", placeholder: "ai OR rust OR video" },
  { id: "google_trends_rss", label: "Google Trends Daily RSS", placeholder: "US, GB, PH, CA, AU, JP..." },
  { id: "devto_api", label: "Dev.to Trending API", placeholder: "top or tag e.g. ai" },
  { id: "web_scrape", label: "Any Website (Rust HTML Scraper)", placeholder: "https://competitor-or-site.com" },
];

const AI_ENGINES = [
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

const SparklineSvg: React.FC<{ points: number[]; color: string }> = ({ points, color }) => {
  const vals = points.length >= 2 ? points : [45, 62, 74];
  const max = Math.max(100, ...vals);
  const min = Math.min(0, ...vals);
  const span = Math.max(1, max - min);
  const w = 96;
  const h = 28;
  const coords = vals.map((v, i) => {
    const x = (i / (vals.length - 1)) * w;
    const y = h - ((v - min) / span) * (h - 4) - 2;
    return `${x.toFixed(1)},${y.toFixed(1)}`;
  });
  return (
    <svg width={w} height={h} viewBox={`0 0 ${w} ${h}`} className="shrink-0 overflow-visible">
      <polyline
        fill="none"
        stroke={color}
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
        points={coords.join(" ")}
      />
      <circle
        cx={coords[coords.length - 1].split(",")[0]}
        cy={coords[coords.length - 1].split(",")[1]}
        r="2.6"
        fill={color}
      />
    </svg>
  );
};

export const TrendsDashboardView: React.FC = () => {
  const {
    trendDashboard,
    trendsSweeping,
    refreshTrends,
    refreshDarwin,
    openBrowserUrl,
    setSection,
    handoffToCaptionDraft,
    handoffToTask,
    launchAiPrompt,
    publishFlowThread,
    pushToast,
  } = usePulse();

  const [activeTab, setActiveTab] = useState<"clusters" | "signals" | "collectors">("clusters");
  const [categoryFilter, setCategoryFilter] = useState("all");
  const [searchQuery, setSearchQuery] = useState("");
  const [sortBy, setSortBy] = useState<"momentum" | "convergence" | "opportunity">("momentum");
  const [synthesizingId, setSynthesizingId] = useState<string | null>(null);
  const [synthesizingAll, setSynthesizingAll] = useState(false);
  const [newNiche, setNewNiche] = useState("");

  // Add Source Form
  const [addingSource, setAddingSource] = useState(false);
  const [srcName, setSrcName] = useState("");
  const [srcType, setSrcType] = useState("rss_atom");
  const [srcCategory, setSrcCategory] = useState("ai_tech");
  const [srcTarget, setSrcTarget] = useState("");
  const [srcKeywords, setSrcKeywords] = useState("");
  const [srcColor, setSrcColor] = useState("#06B6D4");

  const sources = trendDashboard?.sources ?? [];
  const clusters = trendDashboard?.clusters ?? [];
  const signals = trendDashboard?.signals ?? [];
  const timeline = trendDashboard?.velocity_timeline ?? [];
  const settings: TrendSettings = trendDashboard?.settings ?? {
    auto_sync_enabled: true,
    sync_interval_mins: 180,
    auto_ai_synthesize: true,
    auto_absorb_darwin: true,
    ai_engine: "auto",
    focus_niches: ["AI", "Rust", "Creator Tools", "Automation"],
    geo: "US",
  };

  const handleUpdateSettings = async (patch: Partial<TrendSettings>) => {
    const next = { ...settings, ...patch };
    try {
      await api.trendsUpdateSettings(next);
      await refreshTrends();
    } catch (err) {
      pushToast(`Failed saving trend settings: ${String(err)}`, "error");
    }
  };

  const handleRunSweep = async () => {
    try {
      pushToast("Sweeping all enabled Trend Collectors concurrently...", "info");
      const res = await api.trendsRunSweep({
        runAiSynthesis: settings.auto_ai_synthesize,
        absorbDarwin: settings.auto_absorb_darwin,
        aiEngine: settings.ai_engine,
      });
      await refreshTrends();
      if (settings.auto_absorb_darwin) {
        await refreshDarwin();
      }
      pushToast(
        `Trend Sweep complete: ${res.total_signals_24h} signals, ${res.breakout_count} breakouts, ${res.convergence_count} cross-source convergences!`,
        "success"
      );
    } catch (err) {
      pushToast(`Trend sweep error: ${String(err)}`, "error");
    }
  };

  const handleSynthesize = async (clusterId?: string) => {
    if (clusterId) setSynthesizingId(clusterId);
    else setSynthesizingAll(true);
    try {
      await api.trendsSynthesizeClusters(clusterId ?? null, settings.ai_engine);
      await refreshTrends();
      pushToast(
        clusterId ? "AI strategist brief synthesized!" : "Synthesized top breakout clusters with AI!",
        "success"
      );
    } catch (err) {
      pushToast(`AI synthesis failed: ${String(err)}`, "error");
    } finally {
      setSynthesizingId(null);
      setSynthesizingAll(false);
    }
  };

  const handleAbsorbClusterIntoDarwin = async (cluster: TrendCluster) => {
    try {
      await api.darwinAbsorbTrendCluster(cluster.id);
      await refreshDarwin();
      publishFlowThread({
        label: `Absorbed "${cluster.topic}" into DARWIN Constellation Brain`,
        actionLabel: "Open DARWIN",
        accent: "#34D399",
        run: () => setSection("darwin"),
      });
      pushToast(`"${cluster.topic}" absorbed into DARWIN Brain!`, "success");
    } catch (err) {
      pushToast(`DARWIN absorption failed: ${String(err)}`, "error");
    }
  };

  const handleAddSource = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!srcName.trim() || !srcTarget.trim()) return;
    try {
      await api.trendsUpsertSource({
        name: srcName.trim(),
        source_type: srcType,
        category: srcCategory,
        target: srcTarget.trim(),
        keywords_filter: srcKeywords.trim(),
        enabled: true,
        color: srcColor,
      });
      setSrcName("");
      setSrcTarget("");
      setSrcKeywords("");
      setAddingSource(false);
      await refreshTrends();
      pushToast("Added automated Trend Collector! Click Run Sweep to ingest immediately.", "success");
    } catch (err) {
      pushToast(`Failed adding collector: ${String(err)}`, "error");
    }
  };

  const filteredClusters = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return [...clusters]
      .filter((c) => {
        if (categoryFilter !== "all" && c.category !== categoryFilter) return false;
        if (!q) return true;
        return (
          c.topic.toLowerCase().includes(q) ||
          c.top_signal_title.toLowerCase().includes(q) ||
          c.ai_summary.toLowerCase().includes(q) ||
          c.keywords.some((k) => k.toLowerCase().includes(q)) ||
          c.sources.some((s) => s.toLowerCase().includes(q))
        );
      })
      .sort((a, b) => {
        if (sortBy === "convergence") return b.convergence_count - a.convergence_count || b.momentum_score - a.momentum_score;
        if (sortBy === "opportunity") return b.opportunity_score - a.opportunity_score || b.momentum_score - a.momentum_score;
        return b.momentum_score - a.momentum_score;
      });
  }, [categoryFilter, clusters, searchQuery, sortBy]);

  const filteredSignals = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return signals.filter((s) => {
      if (categoryFilter !== "all" && s.category !== categoryFilter) return false;
      if (!q) return true;
      return (
        s.title.toLowerCase().includes(q) ||
        s.source_name.toLowerCase().includes(q) ||
        s.summary.toLowerCase().includes(q)
      );
    });
  }, [categoryFilter, searchQuery, signals]);

  const stageStyle = (stage: string) => {
    switch (stage) {
      case "breakout":
        return { bg: "rgba(244, 63, 94, 0.16)", border: "rgba(244, 63, 94, 0.45)", text: "#FB7185", label: "BREAKOUT" };
      case "accelerating":
        return { bg: "rgba(6, 182, 212, 0.16)", border: "rgba(6, 182, 212, 0.45)", text: "#22D3EE", label: "ACCELERATING" };
      case "peaking":
        return { bg: "rgba(245, 158, 11, 0.15)", border: "rgba(245, 158, 11, 0.4)", text: "#FBBF24", label: "PEAKING" };
      default:
        return { bg: "rgba(148, 163, 184, 0.12)", border: "var(--border-subtle)", text: "var(--text-secondary)", label: stage.toUpperCase() };
    }
  };

  const selectedSourceTypeMeta = SOURCE_TYPES.find((s) => s.id === srcType) ?? SOURCE_TYPES[0];
  const maxTimelineSignals = Math.max(10, ...timeline.map((t) => t.total_signals));

  return (
    <div className="h-full w-full flex flex-col overflow-hidden" style={{ backgroundColor: "var(--bg-canvas)" }}>
      {/* FLAGSHIP COMMAND HEADER */}
      <div
        className="px-5 py-3.5 border-b flex flex-wrap items-center justify-between gap-3 shrink-0"
        style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex items-center gap-3 min-w-0">
          <div
            className="w-9 h-9 rounded-xl flex items-center justify-center shrink-0"
            style={{
              background: "linear-gradient(135deg, rgba(6,182,212,0.22), rgba(16,185,129,0.22))",
              border: "1px solid rgba(6,182,212,0.4)",
              color: "#22D3EE",
            }}
          >
            <Radar className="w-5 h-5" />
          </div>
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <h1 className="text-[15.5px] font-bold tracking-tight">Autonomous Trends Radar</h1>
              <span
                className="text-[10px] font-mono px-2 py-0.5 rounded-full border"
                style={{
                  backgroundColor: settings.auto_sync_enabled ? "rgba(16,185,129,0.14)" : "var(--bg-canvas)",
                  borderColor: settings.auto_sync_enabled ? "rgba(16,185,129,0.38)" : "var(--border-subtle)",
                  color: settings.auto_sync_enabled ? "#34D399" : "var(--text-muted)",
                }}
              >
                {settings.auto_sync_enabled ? `AUTO EVERY ${settings.sync_interval_mins}m` : "MANUAL MODE"}
              </span>
            </div>
            <p className="text-[11px] truncate" style={{ color: "var(--text-muted)" }}>
              Zero-API-key Rust multi-protocol collectors · Cross-source breakout convergence · Local/Cloud AI strategist → DARWIN Brain
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2 flex-wrap">
          {/* AI Engine Picker */}
          <select
            value={settings.ai_engine}
            onChange={(e) => void handleUpdateSettings({ ai_engine: e.target.value })}
            className="h-8 px-2.5 rounded-xl border text-[11px] font-medium outline-none cursor-pointer"
            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)", color: "var(--text-primary)" }}
            title="Select Local GPU or Cloud AI API for Trend Synthesis"
          >
            {AI_ENGINES.map((eng) => (
              <option key={eng.id} value={eng.id}>
                {eng.label}
              </option>
            ))}
          </select>

          {/* Auto-Sync Cadence */}
          <select
            value={settings.auto_sync_enabled ? settings.sync_interval_mins : 0}
            onChange={(e) => {
              const mins = Number(e.target.value);
              void handleUpdateSettings({
                auto_sync_enabled: mins > 0,
                sync_interval_mins: mins > 0 ? mins : settings.sync_interval_mins,
              });
            }}
            className="h-8 px-2.5 rounded-xl border text-[11px] font-medium outline-none cursor-pointer"
            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)", color: "var(--text-primary)" }}
            title="Background Tokio Auto-Sweep schedule"
          >
            <option value={0}>Auto-Sync: Off</option>
            <option value={30}>Every 30m</option>
            <option value={60}>Every 1h</option>
            <option value={180}>Every 3h</option>
            <option value={360}>Every 6h</option>
            <option value={720}>Every 12h</option>
            <option value={1440}>Daily</option>
          </select>

          <button
            type="button"
            disabled={synthesizingAll || clusters.length === 0}
            onClick={() => void handleSynthesize()}
            className="h-8 px-3 rounded-xl border text-[11.5px] font-semibold flex items-center gap-1.5 cursor-pointer transition-colors disabled:opacity-40"
            style={{
              backgroundColor: "rgba(16, 185, 129, 0.14)",
              borderColor: "rgba(16, 185, 129, 0.4)",
              color: "#34D399",
            }}
          >
            <Sparkles className={`w-3.5 h-3.5 ${synthesizingAll ? "animate-spin" : ""}`} />
            {synthesizingAll ? "Synthesizing..." : "AI Synthesize"}
          </button>

          <button
            type="button"
            disabled={trendsSweeping}
            onClick={() => void handleRunSweep()}
            className="h-8 px-3.5 rounded-xl text-[11.5px] font-semibold flex items-center gap-1.5 cursor-pointer transition-all disabled:opacity-60"
            style={{ backgroundColor: "#06B6D4", color: "#041318" }}
          >
            <RefreshCw className={`w-3.5 h-3.5 ${trendsSweeping ? "animate-spin" : ""}`} />
            {trendsSweeping ? "Sweeping Sources..." : "Run Trend Sweep"}
          </button>
        </div>
      </div>

      {/* SCROLLABLE DASHBOARD BODY */}
      <div className="flex-1 overflow-y-auto p-5 space-y-5">
        {/* EXECUTIVE KPI STRIP + LIVE VELOCITY TELEMETRY */}
        <div className="grid grid-cols-1 xl:grid-cols-12 gap-3.5">
          {/* 4 KPI Metrics */}
          <div className="xl:col-span-7 grid grid-cols-2 sm:grid-cols-4 gap-2.5">
            {[
              {
                label: "Signals (24h)",
                value: (trendDashboard?.total_signals_24h ?? 0).toLocaleString(),
                sub: `${signals.length} in 48h window`,
                color: "#22D3EE",
                icon: <Activity className="w-4 h-4" />,
              },
              {
                label: "Breakout Spikes",
                value: (trendDashboard?.breakout_count ?? 0).toLocaleString(),
                sub: "High-velocity topics",
                color: "#FB7185",
                icon: <Flame className="w-4 h-4" />,
              },
              {
                label: "Convergences",
                value: (trendDashboard?.convergence_count ?? 0).toLocaleString(),
                sub: "2+ platforms agree",
                color: "#34D399",
                icon: <Zap className="w-4 h-4" />,
              },
              {
                label: "Active Collectors",
                value: `${sources.filter((s) => s.enabled).length}/${sources.length}`,
                sub: trendDashboard?.last_sweep_at
                  ? `Last ${trendDashboard.last_sweep_at.slice(11, 16)} UTC`
                  : "Ready to sweep",
                color: "#A5B4FC",
                icon: <Radio className="w-4 h-4" />,
              },
            ].map((kpi) => (
              <div
                key={kpi.label}
                className="p-3.5 rounded-2xl border flex flex-col justify-between gap-2"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              >
                <div className="flex items-center justify-between">
                  <span className="text-[10.5px] font-medium" style={{ color: "var(--text-muted)" }}>
                    {kpi.label}
                  </span>
                  <span style={{ color: kpi.color }}>{kpi.icon}</span>
                </div>
                <div>
                  <div className="text-2xl font-bold font-mono leading-none" style={{ color: kpi.color }}>
                    {kpi.value}
                  </div>
                  <div className="text-[10px] mt-1 truncate" style={{ color: "var(--text-muted)" }}>
                    {kpi.sub}
                  </div>
                </div>
              </div>
            ))}
          </div>

          {/* Velocity Timeline Mini-Chart + DARWIN Auto-Feed Status */}
          <div
            className="xl:col-span-5 p-3.5 rounded-2xl border flex flex-col justify-between gap-2"
            style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
          >
            <div className="flex items-center justify-between gap-2">
              <span className="text-[11px] font-semibold flex items-center gap-1.5">
                <TrendingUp className="w-3.5 h-3.5 text-cyan-400" />
                Momentum & Signal Velocity Curve
              </span>
              <button
                type="button"
                onClick={() => void handleUpdateSettings({ auto_absorb_darwin: !settings.auto_absorb_darwin })}
                className="flex items-center gap-1 px-2 py-0.5 rounded-lg border text-[10px] font-medium cursor-pointer"
                style={{
                  backgroundColor: settings.auto_absorb_darwin ? "rgba(52,211,153,0.14)" : "transparent",
                  borderColor: settings.auto_absorb_darwin ? "rgba(52,211,153,0.4)" : "var(--border-subtle)",
                  color: settings.auto_absorb_darwin ? "#34D399" : "var(--text-muted)",
                }}
                title="Automatically absorb breakout clusters into DARWIN Constellation Brain on every sweep"
              >
                <Brain className="w-3 h-3" />
                DARWIN Feed: {settings.auto_absorb_darwin ? "ON" : "OFF"}
              </button>
            </div>
            {timeline.length === 0 ? (
              <div className="h-14 flex items-center justify-center text-[11px]" style={{ color: "var(--text-muted)" }}>
                Run your first Trend Sweep to start plotting historical momentum curves.
              </div>
            ) : (
              <div className="h-14 flex items-end gap-1 pt-1">
                {timeline.map((b, idx) => {
                  const pct = Math.max(14, Math.round((b.total_signals / maxTimelineSignals) * 100));
                  return (
                    <div
                      key={`${b.label}-${idx}`}
                      className="flex-1 flex flex-col items-center gap-0.5 group relative"
                      title={`${b.label}: ${b.total_signals} signals · Avg momentum ${b.avg_momentum} · ${b.breakouts} breakouts`}
                    >
                      <div
                        className="w-full rounded-t-md transition-all"
                        style={{
                          height: `${Math.round((pct / 100) * 44)}px`,
                          background:
                            b.breakouts > 0
                              ? "linear-gradient(180deg, #FB7185, #06B6D4)"
                              : "linear-gradient(180deg, #22D3EE, #6366F1)",
                          opacity: 0.85,
                        }}
                      />
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        </div>

        {/* FOCUS NICHES PRIORITY BAR */}
        <div
          className="px-3.5 py-2.5 rounded-2xl border flex flex-wrap items-center gap-2"
          style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
        >
          <span className="text-[10.5px] font-semibold uppercase tracking-wider shrink-0" style={{ color: "var(--text-muted)" }}>
            Focus Niches (Priority Boost):
          </span>
          {settings.focus_niches.map((niche) => (
            <span
              key={niche}
              className="inline-flex items-center gap-1 px-2.5 py-0.5 rounded-lg text-[11px] font-medium bg-cyan-500/12 text-cyan-300 border border-cyan-500/25"
            >
              {niche}
              <button
                type="button"
                onClick={() =>
                  void handleUpdateSettings({
                    focus_niches: settings.focus_niches.filter((x) => x !== niche),
                  })
                }
                className="hover:text-white cursor-pointer"
              >
                <X className="w-2.5 h-2.5" />
              </button>
            </span>
          ))}
          <form
            onSubmit={(e) => {
              e.preventDefault();
              const clean = newNiche.trim();
              if (!clean || settings.focus_niches.includes(clean)) return;
              void handleUpdateSettings({ focus_niches: [...settings.focus_niches, clean] });
              setNewNiche("");
            }}
            className="inline-flex items-center gap-1"
          >
            <input
              value={newNiche}
              onChange={(e) => setNewNiche(e.target.value)}
              placeholder="+ Add niche..."
              className="h-6 w-28 px-2 rounded-lg border text-[11px] outline-none"
              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
            />
          </form>
          <div className="ml-auto flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => setSection("automations")}
              className="flex items-center gap-1 px-2.5 py-1 rounded-lg border text-[10.5px] hover:bg-white/5 cursor-pointer"
              style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
            >
              <Workflow className="w-3 h-3 text-emerald-400" />
              Automation Flow
            </button>
            <button
              type="button"
              onClick={() => setSection("browser")}
              className="flex items-center gap-1 px-2.5 py-1 rounded-lg border text-[10.5px] hover:bg-white/5 cursor-pointer"
              style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
            >
              <Globe className="w-3 h-3 text-cyan-400" />
              Pulse Browser
            </button>
          </div>
        </div>

        {/* NAVIGATION TABS + FILTERS */}
        <div className="flex flex-wrap items-center justify-between gap-2.5">
          <div
            className="inline-flex items-center p-1 rounded-xl border gap-1"
            style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
          >
            {(
              [
                { id: "clusters", label: `Breakout Clusters (${filteredClusters.length})`, icon: <Flame className="w-3.5 h-3.5" /> },
                { id: "signals", label: `Live Signal Stream (${filteredSignals.length})`, icon: <Activity className="w-3.5 h-3.5" /> },
                { id: "collectors", label: `Automated Collectors (${sources.length})`, icon: <Radio className="w-3.5 h-3.5" /> },
              ] as const
            ).map((t) => {
              const act = activeTab === t.id;
              return (
                <button
                  key={t.id}
                  type="button"
                  onClick={() => setActiveTab(t.id)}
                  className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-[11.5px] font-semibold cursor-pointer transition-colors"
                  style={{
                    backgroundColor: act ? "rgba(6, 182, 212, 0.18)" : "transparent",
                    color: act ? "#22D3EE" : "var(--text-secondary)",
                  }}
                >
                  {t.icon}
                  {t.label}
                </button>
              );
            })}
          </div>

          {activeTab !== "collectors" && (
            <div className="flex items-center gap-2 flex-wrap">
              <div
                className="flex items-center gap-1.5 h-8 px-2.5 rounded-xl border"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              >
                <Search className="w-3.5 h-3.5 opacity-55" />
                <input
                  value={searchQuery}
                  onChange={(e) => setSearchQuery(e.target.value)}
                  placeholder="Filter topics, keywords, sources..."
                  className="bg-transparent text-[11.5px] outline-none w-44"
                />
              </div>
              {activeTab === "clusters" && (
                <select
                  value={sortBy}
                  onChange={(e) => setSortBy(e.target.value as "momentum" | "convergence" | "opportunity")}
                  className="h-8 px-2.5 rounded-xl border text-[11px] outline-none cursor-pointer"
                  style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                >
                  <option value="momentum">Sort: Breakout Momentum</option>
                  <option value="convergence">Sort: Cross-Source Convergence</option>
                  <option value="opportunity">Sort: AI Opportunity Score</option>
                </select>
              )}
            </div>
          )}
        </div>

        {/* CATEGORY PILLS */}
        {activeTab !== "collectors" && (
          <div className="flex items-center gap-1.5 overflow-x-auto pb-0.5">
            {CATEGORIES.map((cat) => {
              const act = categoryFilter === cat.id;
              return (
                <button
                  key={cat.id}
                  type="button"
                  onClick={() => setCategoryFilter(cat.id)}
                  className="px-2.5 py-1 rounded-lg border text-[11px] font-medium cursor-pointer shrink-0 transition-colors"
                  style={{
                    backgroundColor: act ? "rgba(6, 182, 212, 0.16)" : "var(--bg-surface)",
                    borderColor: act ? "rgba(6, 182, 212, 0.45)" : "var(--border-subtle)",
                    color: act ? "#22D3EE" : "var(--text-secondary)",
                  }}
                >
                  {cat.label}
                </button>
              );
            })}
          </div>
        )}

        {/* TAB 1: BREAKOUT CLUSTERS */}
        {activeTab === "clusters" && (
          <>
            {filteredClusters.length === 0 ? (
              <div
                className="p-12 rounded-2xl border text-center space-y-4"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              >
                <div className="w-14 h-14 rounded-2xl mx-auto flex items-center justify-center bg-cyan-500/15 text-cyan-400">
                  <Radar className="w-7 h-7" />
                </div>
                <div className="space-y-1.5 max-w-lg mx-auto">
                  <h2 className="text-[16px] font-bold">Ready to Sweep Live Global Trends</h2>
                  <p className="text-[12.5px] leading-relaxed" style={{ color: "var(--text-muted)" }}>
                    {sources.filter((s) => s.enabled).length} zero-API-key Rust collectors (Google Trends, Hacker News, GitHub Rising, Reddit, Dev.to, Google News & Product Hunt) are armed. Click{" "}
                    <span className="text-cyan-400 font-semibold">Run Trend Sweep</span> to pull live velocity data, detect cross-platform breakouts, synthesize creative angles with AI, and feed DARWIN Brain automatically.
                  </p>
                </div>
                <button
                  type="button"
                  disabled={trendsSweeping}
                  onClick={() => void handleRunSweep()}
                  className="px-5 py-2.5 rounded-xl text-[12.5px] font-semibold cursor-pointer inline-flex items-center gap-2"
                  style={{ backgroundColor: "#06B6D4", color: "#041318" }}
                >
                  <RefreshCw className={`w-4 h-4 ${trendsSweeping ? "animate-spin" : ""}`} />
                  {trendsSweeping ? "Sweeping Collectors..." : "Launch First Autonomous Sweep"}
                </button>
              </div>
            ) : (
              <div className="grid grid-cols-1 lg:grid-cols-2 gap-3.5">
                {filteredClusters.map((cluster) => {
                  const st = stageStyle(cluster.stage);
                  const isSynthBusy = synthesizingId === cluster.id;
                  return (
                    <div
                      key={cluster.id}
                      className="p-4 rounded-2xl border flex flex-col justify-between gap-3 transition-all hover:border-cyan-500/40"
                      style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                    >
                      <div className="space-y-2.5">
                        {/* Top Header: Stage + Convergence + Sparkline */}
                        <div className="flex items-start justify-between gap-3">
                          <div className="space-y-1 min-w-0 flex-1">
                            <div className="flex items-center gap-1.5 flex-wrap">
                              <span
                                className="px-2 py-0.5 rounded-md border text-[9.5px] font-bold tracking-wider"
                                style={{ backgroundColor: st.bg, borderColor: st.border, color: st.text }}
                              >
                                {st.label}
                              </span>
                              {cluster.convergence_count >= 2 && (
                                <span className="px-2 py-0.5 rounded-md text-[9.5px] font-bold bg-emerald-500/15 text-emerald-300 border border-emerald-500/35">
                                  ⚡ {cluster.convergence_count} SOURCES CONVERGING
                                </span>
                              )}
                              {cluster.predicted_lifespan && (
                                <span className="px-1.5 py-0.5 rounded-md text-[9.5px] font-mono bg-white/5 uppercase" style={{ color: "var(--text-muted)" }}>
                                  {cluster.predicted_lifespan}
                                </span>
                              )}
                            </div>
                            <h3 className="text-[14.5px] font-bold leading-snug">{cluster.topic}</h3>
                          </div>

                          <div className="flex flex-col items-end gap-1 shrink-0">
                            <div className="flex items-baseline gap-1.5">
                              <span className="text-[18px] font-bold font-mono" style={{ color: st.text }}>
                                {Math.round(cluster.momentum_score)}
                              </span>
                              <span className="text-[10px] font-mono text-emerald-400">
                                +{Math.round(cluster.velocity_delta_pct)}%
                              </span>
                            </div>
                            <SparklineSvg points={cluster.sparkline} color={st.text} />
                          </div>
                        </div>

                        {/* Top Lead Signal & Source Pills */}
                        <button
                          type="button"
                          onClick={() => void openBrowserUrl(cluster.top_signal_url, cluster.topic)}
                          className="w-full text-left px-2.5 py-1.5 rounded-xl border hover:border-cyan-500/40 cursor-pointer flex items-center justify-between gap-2"
                          style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                        >
                          <span className="text-[11.5px] truncate">{cluster.top_signal_title}</span>
                          <ExternalLink className="w-3 h-3 text-cyan-400 shrink-0" />
                        </button>

                        <div className="flex items-center gap-1.5 flex-wrap">
                          {cluster.sources.map((s) => (
                            <span
                              key={s}
                              className="px-2 py-0.5 rounded-md text-[10px] font-medium border"
                              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                            >
                              {s}
                            </span>
                          ))}
                          <span className="text-[10px] font-mono ml-auto" style={{ color: "var(--text-muted)" }}>
                            {cluster.signal_count} signal{cluster.signal_count === 1 ? "" : "s"}
                          </span>
                        </div>

                        {/* AI Strategist Insight Box */}
                        {cluster.ai_summary ? (
                          <div
                            className="p-3 rounded-xl border space-y-2"
                            style={{
                              backgroundColor: "rgba(16, 185, 129, 0.06)",
                              borderColor: "rgba(16, 185, 129, 0.24)",
                            }}
                          >
                            <div className="flex items-center justify-between gap-2 text-[10px]">
                              <span className="font-semibold text-emerald-400 flex items-center gap-1">
                                <Sparkles className="w-3 h-3" />
                                AI Trend Strategist · Opportunity {cluster.opportunity_score}/100
                              </span>
                              <span className="font-mono opacity-65 truncate max-w-[160px]">
                                {cluster.ai_engine_used}
                              </span>
                            </div>
                            <p className="text-[11.5px] leading-relaxed" style={{ color: "var(--text-primary)" }}>
                              {cluster.ai_summary}
                            </p>
                            {cluster.why_trending && (
                              <p className="text-[11px]" style={{ color: "var(--text-secondary)" }}>
                                <strong className="text-cyan-300">Catalyst:</strong> {cluster.why_trending}
                              </p>
                            )}
                            {cluster.creative_angles.length > 0 && (
                              <div className="space-y-1 pt-0.5">
                                <div className="text-[9.5px] font-semibold uppercase tracking-wider text-emerald-300/80">
                                  Viral Content / Builder Angles
                                </div>
                                {cluster.creative_angles.slice(0, 3).map((ang, idx) => (
                                  <div
                                    key={idx}
                                    className="text-[11px] flex items-start gap-1.5"
                                    style={{ color: "var(--text-secondary)" }}
                                  >
                                    <span className="text-emerald-400 font-mono">{idx + 1}.</span>
                                    <span>{ang}</span>
                                  </div>
                                ))}
                              </div>
                            )}
                          </div>
                        ) : (
                          <button
                            type="button"
                            disabled={isSynthBusy}
                            onClick={() => void handleSynthesize(cluster.id)}
                            className="w-full py-2 rounded-xl border border-dashed text-[11px] font-medium flex items-center justify-center gap-1.5 cursor-pointer hover:bg-emerald-500/10 text-emerald-400"
                            style={{ borderColor: "rgba(16,185,129,0.35)" }}
                          >
                            <Sparkles className={`w-3.5 h-3.5 ${isSynthBusy ? "animate-spin" : ""}`} />
                            {isSynthBusy ? "Synthesizing with AI..." : "Generate AI Strategy & Viral Angles"}
                          </button>
                        )}
                      </div>

                      {/* Harmonious Cross-Chamber Action Row */}
                      <div
                        className="pt-2.5 border-t flex items-center gap-1.5 flex-wrap"
                        style={{ borderColor: "var(--border-subtle)" }}
                      >
                        <button
                          type="button"
                          onClick={() => void handleAbsorbClusterIntoDarwin(cluster)}
                          className="flex items-center gap-1 px-2.5 py-1 rounded-lg text-[10.5px] font-semibold cursor-pointer"
                          style={{
                            backgroundColor: "rgba(52, 211, 153, 0.14)",
                            color: "#34D399",
                            border: "1px solid rgba(52, 211, 153, 0.35)",
                          }}
                          title="Absorb into DARWIN Constellation Brain"
                        >
                          <Brain className="w-3 h-3" />
                          Absorb → DARWIN
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            void handoffToCaptionDraft({
                              title: `Trend Hook · ${cluster.topic}`,
                              platform: "tiktok",
                              hook:
                                cluster.creative_angles[0] ||
                                `Why ${cluster.topic} is blowing up across ${cluster.sources.join(" & ")} right now:`,
                              caption: `${cluster.ai_summary || cluster.top_signal_title}\n\n${cluster.why_trending}\n\nSource: ${cluster.top_signal_url}`,
                              hashtags: cluster.keywords.slice(0, 5).map((k) => `#${k.replace(/[^a-zA-Z0-9]/g, "")}`),
                            })
                          }
                          className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[10.5px] cursor-pointer hover:bg-white/5"
                          style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                        >
                          <FilePenLine className="w-3 h-3 text-rose-400" />
                          Draft Hook
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            void handoffToTask({
                              title: `Capitalize on trend: ${cluster.topic}`,
                              notesMd: `${cluster.ai_summary}\n\nTop Signal: ${cluster.top_signal_title}\n${cluster.top_signal_url}`,
                              horizon: "today",
                            })
                          }
                          className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[10.5px] cursor-pointer hover:bg-white/5"
                          style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                        >
                          <ListTodo className="w-3 h-3 text-amber-400" />
                          + Task
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            launchAiPrompt(
                              `Deep-dive this breakout trend from Pulse Trends Radar and build me an execution plan + 5-scene storyboard script:\nTopic: ${cluster.topic} (${cluster.stage}, ${cluster.momentum_score}/100 across ${cluster.sources.join(", ")})\nSummary: ${cluster.ai_summary || cluster.top_signal_title}\nSource: ${cluster.top_signal_url}`
                            )
                          }
                          className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[10.5px] cursor-pointer hover:bg-white/5 ml-auto"
                          style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                        >
                          <Bot className="w-3 h-3 text-indigo-400" />
                          Deep Dive AI
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </>
        )}

        {/* TAB 2: LIVE RAW SIGNAL STREAM */}
        {activeTab === "signals" && (
          <div className="space-y-2">
            {filteredSignals.length === 0 ? (
              <div className="p-8 rounded-2xl border text-center text-[12px]" style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)", color: "var(--text-muted)" }}>
                No signals match this filter yet. Click <strong>Run Trend Sweep</strong> to collect live signals.
              </div>
            ) : (
              filteredSignals.slice(0, 80).map((sig) => (
                <div
                  key={sig.id}
                  className="p-3 rounded-xl border flex items-center justify-between gap-3 hover:border-cyan-500/40 transition-colors"
                  style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                >
                  <div className="min-w-0 flex-1 space-y-1">
                    <div className="flex items-center gap-2 flex-wrap">
                      <span className="px-2 py-0.5 rounded-md text-[10px] font-semibold bg-cyan-500/12 text-cyan-300">
                        {sig.source_name}
                      </span>
                      <span className="text-[10px] font-mono text-emerald-400">
                        Vel {Math.round(sig.velocity_score)}
                      </span>
                      {sig.engagement_delta > 0 && (
                        <span className="text-[10px] font-mono text-rose-400">
                          +{Math.round(sig.engagement_delta)} surge
                        </span>
                      )}
                      <span className="text-[10px] font-mono" style={{ color: "var(--text-muted)" }}>
                        <Clock className="w-2.5 h-2.5 inline mr-0.5" />
                        {sig.last_seen_at.slice(5, 16).replace("T", " ")}
                      </span>
                    </div>
                    <button
                      type="button"
                      onClick={() => void openBrowserUrl(sig.url, sig.title)}
                      className="text-[13px] font-semibold hover:text-cyan-300 text-left cursor-pointer block truncate max-w-full"
                    >
                      {sig.title}
                    </button>
                    {sig.summary && (
                      <p className="text-[11px] line-clamp-1" style={{ color: "var(--text-muted)" }}>
                        {sig.summary}
                      </p>
                    )}
                  </div>
                  <div className="flex items-center gap-1.5 shrink-0">
                    <button
                      type="button"
                      onClick={async () => {
                        await api.darwinAbsorbThought({
                          title: sig.title,
                          content: `${sig.summary}\n\nSource: ${sig.source_name}\nURL: ${sig.url}`,
                          kind: "trend",
                          concepts: sig.keywords,
                        });
                        await refreshDarwin();
                        pushToast(`Absorbed signal into DARWIN Brain`, "success");
                      }}
                      className="p-1.5 rounded-lg border hover:bg-emerald-500/15 text-emerald-400 cursor-pointer"
                      style={{ borderColor: "var(--border-subtle)" }}
                      title="Absorb signal into DARWIN"
                    >
                      <Brain className="w-3.5 h-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => void openBrowserUrl(sig.url, sig.title)}
                      className="p-1.5 rounded-lg border hover:bg-cyan-500/15 text-cyan-400 cursor-pointer"
                      style={{ borderColor: "var(--border-subtle)" }}
                      title="Open in Pulse Browser"
                    >
                      <ExternalLink className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>
              ))
            )}
          </div>
        )}

        {/* TAB 3: AUTOMATED COLLECTORS MANAGER */}
        {activeTab === "collectors" && (
          <div className="space-y-3.5">
            <div className="flex items-center justify-between gap-2">
              <div className="text-[12px]" style={{ color: "var(--text-secondary)" }}>
                Add unlimited RSS/Atom feeds, YouTube channels, Google News queries, Reddit subreddits, GitHub queries, Hacker News topics, or custom websites.
              </div>
              <button
                type="button"
                onClick={() => setAddingSource((v) => !v)}
                className="px-3 py-1.5 rounded-xl text-[11.5px] font-semibold flex items-center gap-1.5 cursor-pointer shrink-0"
                style={{ backgroundColor: "#06B6D4", color: "#041318" }}
              >
                <Plus className="w-3.5 h-3.5" />
                Add Collector
              </button>
            </div>

            {addingSource && (
              <form
                onSubmit={(e) => void handleAddSource(e)}
                className="p-4 rounded-2xl border space-y-3"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "rgba(6,182,212,0.4)" }}
              >
                <div className="grid grid-cols-1 md:grid-cols-3 gap-2.5">
                  <div className="space-y-1">
                    <label className="text-[10.5px] font-medium opacity-75">Collector Name</label>
                    <input
                      required
                      value={srcName}
                      onChange={(e) => setSrcName(e.target.value)}
                      placeholder="e.g. YouTube AI Builders / r/LocalLLaMA"
                      className="w-full h-8 px-2.5 rounded-xl border text-[12px] outline-none"
                      style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                    />
                  </div>
                  <div className="space-y-1">
                    <label className="text-[10.5px] font-medium opacity-75">Protocol / Collector Engine</label>
                    <select
                      value={srcType}
                      onChange={(e) => setSrcType(e.target.value)}
                      className="w-full h-8 px-2.5 rounded-xl border text-[12px] outline-none"
                      style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                    >
                      {SOURCE_TYPES.map((st) => (
                        <option key={st.id} value={st.id}>
                          {st.label}
                        </option>
                      ))}
                    </select>
                  </div>
                  <div className="space-y-1">
                    <label className="text-[10.5px] font-medium opacity-75">Category</label>
                    <select
                      value={srcCategory}
                      onChange={(e) => setSrcCategory(e.target.value)}
                      className="w-full h-8 px-2.5 rounded-xl border text-[12px] outline-none"
                      style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                    >
                      {CATEGORIES.filter((c) => c.id !== "all").map((c) => (
                        <option key={c.id} value={c.id}>
                          {c.label}
                        </option>
                      ))}
                    </select>
                  </div>
                </div>
                <div className="grid grid-cols-1 md:grid-cols-3 gap-2.5">
                  <div className="md:col-span-2 space-y-1">
                    <label className="text-[10.5px] font-medium opacity-75">Target (URL / Subreddit / Query / Geo)</label>
                    <input
                      required
                      value={srcTarget}
                      onChange={(e) => setSrcTarget(e.target.value)}
                      placeholder={selectedSourceTypeMeta.placeholder}
                      className="w-full h-8 px-2.5 rounded-xl border text-[12px] font-mono outline-none"
                      style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                    />
                  </div>
                  <div className="space-y-1">
                    <label className="text-[10.5px] font-medium opacity-75">Optional Keyword Filter</label>
                    <div className="flex items-center gap-1.5">
                      <input
                        value={srcKeywords}
                        onChange={(e) => setSrcKeywords(e.target.value)}
                        placeholder="comma, separated"
                        className="flex-1 h-8 px-2.5 rounded-xl border text-[12px] outline-none"
                        style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                      />
                      <input
                        type="color"
                        value={srcColor}
                        onChange={(e) => setSrcColor(e.target.value)}
                        className="w-8 h-8 rounded-lg border cursor-pointer bg-transparent"
                        style={{ borderColor: "var(--border-subtle)" }}
                      />
                    </div>
                  </div>
                </div>
                <div className="flex items-center justify-end gap-2">
                  <button
                    type="button"
                    onClick={() => setAddingSource(false)}
                    className="px-3 py-1.5 rounded-xl border text-[11.5px] cursor-pointer hover:bg-white/5"
                    style={{ borderColor: "var(--border-subtle)" }}
                  >
                    Cancel
                  </button>
                  <button
                    type="submit"
                    className="px-4 py-1.5 rounded-xl text-[11.5px] font-semibold cursor-pointer"
                    style={{ backgroundColor: "#06B6D4", color: "#041318" }}
                  >
                    Save Collector
                  </button>
                </div>
              </form>
            )}

            <div className="grid grid-cols-1 md:grid-cols-2 gap-2.5">
              {sources.map((src: TrendSource) => (
                <div
                  key={src.id}
                  className="p-3.5 rounded-2xl border flex items-center justify-between gap-3"
                  style={{
                    backgroundColor: "var(--bg-surface)",
                    borderColor: src.last_error ? "rgba(244,63,94,0.4)" : "var(--border-subtle)",
                    opacity: src.enabled ? 1 : 0.55,
                  }}
                >
                  <div className="min-w-0 flex-1 space-y-0.5">
                    <div className="flex items-center gap-2">
                      <span className="w-2.5 h-2.5 rounded-full shrink-0" style={{ backgroundColor: src.color }} />
                      <span className="text-[12.5px] font-semibold truncate">{src.name}</span>
                      <span className="text-[9.5px] font-mono px-1.5 py-0.5 rounded bg-white/5 uppercase shrink-0" style={{ color: "var(--text-muted)" }}>
                        {src.source_type}
                      </span>
                    </div>
                    <div className="text-[10.5px] font-mono truncate" style={{ color: "var(--text-muted)" }}>
                      {src.target}
                    </div>
                    <div className="text-[10px] flex items-center gap-2" style={{ color: src.last_error ? "#FB7185" : "var(--text-muted)" }}>
                      {src.last_error ? (
                        <span className="truncate">Error: {src.last_error}</span>
                      ) : (
                        <span>
                          <Layers className="w-2.5 h-2.5 inline mr-0.5" />
                          {src.signal_count} signals · {src.last_fetched_at ? `Synced ${src.last_fetched_at.slice(11, 16)} UTC` : "Not yet swept"}
                        </span>
                      )}
                    </div>
                  </div>

                  <div className="flex items-center gap-1.5 shrink-0">
                    <button
                      type="button"
                      onClick={async () => {
                        await api.trendsUpsertSource({
                          id: src.id,
                          name: src.name,
                          source_type: src.source_type,
                          category: src.category,
                          target: src.target,
                          keywords_filter: src.keywords_filter,
                          enabled: !src.enabled,
                          color: src.color,
                        });
                        await refreshTrends();
                      }}
                      className="px-2 py-1 rounded-lg border text-[10.5px] font-medium cursor-pointer flex items-center gap-1"
                      style={{
                        borderColor: src.enabled ? "rgba(16,185,129,0.4)" : "var(--border-subtle)",
                        color: src.enabled ? "#34D399" : "var(--text-muted)",
                      }}
                    >
                      {src.enabled && <Check className="w-3 h-3" />}
                      {src.enabled ? "On" : "Off"}
                    </button>
                    <button
                      type="button"
                      onClick={async () => {
                        await api.trendsDeleteSource(src.id);
                        await refreshTrends();
                        pushToast(`Removed collector "${src.name}"`, "info");
                      }}
                      className="p-1.5 rounded-lg hover:bg-rose-500/15 hover:text-rose-400 cursor-pointer"
                      style={{ color: "var(--text-muted)" }}
                      title="Delete collector"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}
      </div>
    </div>
  );
};
