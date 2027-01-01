import React, { useMemo, useState } from "react";
import { useAutoAnimate } from "@formkit/auto-animate/react";
import { AnimatePresence, motion } from "motion/react";
import {
  Activity,
  ArrowUpRight,
  Bot,
  Brain,
  Check,
  ChevronRight,
  Clapperboard,
  Clock,
  Copy,
  ExternalLink,
  FilePenLine,
  Flame,
  Gauge,
  Globe,
  Layers,
  ListTodo,
  Plus,
  Radar,
  Radio,
  RefreshCw,
  Search,
  SlidersHorizontal,
  Sparkles,
  Target,
  Trash2,
  TrendingUp,
  Workflow,
  X,
  Zap,
} from "lucide-react";
import { backdropVariants, springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type { TrendCluster, TrendSettings, TrendSignal, TrendSource } from "../../types";
import { HoloSelect, type HoloSelectOption } from "../common/HoloSelect";
import { GlareHover, HyperText, MagicCard, NumberTicker, SpotlightCard } from "../fx";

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
  { id: "huggingface_trending", label: "HuggingFace Daily Papers & Models", placeholder: "papers+models, papers, or models" },
  { id: "wikipedia_spikes", label: "Wikipedia Global Traffic Spikes", placeholder: "en, es, fr, de, ja..." },
  { id: "bluesky_trending", label: "Bluesky Live Social Trends", placeholder: "trending or keyword e.g. AI agents" },
  { id: "mastodon_trending", label: "Mastodon / Fediverse Trending Links", placeholder: "mastodon.social, hachyderm.io..." },
  { id: "lobsters_json", label: "Lobste.rs Systems & Engineering", placeholder: "hottest or tag e.g. rust, ai" },
  { id: "arxiv_live", label: "arXiv Live Research Preprints", placeholder: "cs.AI+cs.LG, cs.CV, cs.CL..." },
  { id: "reddit_json", label: "Reddit Subreddit (Rising + Hot + RSS)", placeholder: "technology (without r/)" },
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

const formatVelocityBadge = (deltaPct: number, sparkline: number[]): { text: string; color: string } => {
  const rounded = Math.round(deltaPct);
  if ((sparkline?.length ?? 0) <= 1 && rounded === 0) {
    return { text: "NEW", color: "#38BDF8" };
  }
  if (rounded > 0) return { text: `+${rounded}%`, color: "#34D399" };
  if (rounded < 0) return { text: `${rounded}%`, color: "#FB7185" };
  return { text: "0%", color: "#94A3B8" };
};

const RADAR_PRESETS: Array<{
  id: string;
  label: string;
  desc: string;
  patch: Partial<TrendSettings>;
}> = [
  {
    id: "ai_builder",
    label: "AI Builder",
    desc: "Models, Agents, Rust, GitHub, arXiv & HuggingFace",
    patch: {
      focus_niches: ["AI", "LLM", "Agents", "Rust", "Local AI", "Open Source"],
      time_window_hours: 48,
      min_momentum: 30,
      min_convergence: 1,
      darwin_min_momentum: 55,
      darwin_max_absorb: 10,
      source_weights: {
        hackernews_api: 1.35,
        github_trending: 1.4,
        huggingface_papers: 1.45,
        arxiv_rss: 1.3,
        reddit_json: 1.0,
        wikipedia_pageviews: 0.75,
      },
    },
  },
  {
    id: "viral_creator",
    label: "Viral Creator",
    desc: "Fast-moving culture, YouTube, Bluesky, Reddit & Google Trends",
    patch: {
      focus_niches: ["Creator", "TikTok", "YouTube", "AI Video", "Viral", "Tech"],
      time_window_hours: 24,
      min_momentum: 25,
      min_convergence: 1,
      darwin_min_momentum: 50,
      darwin_max_absorb: 12,
      source_weights: {
        google_trends_rss: 1.4,
        reddit_json: 1.3,
        youtube_rss: 1.35,
        bluesky_trends: 1.25,
        wikipedia_pageviews: 1.15,
        arxiv_rss: 0.65,
      },
    },
  },
  {
    id: "dev_oss",
    label: "Dev & OSS",
    desc: "High-signal engineering releases, frameworks & security",
    patch: {
      focus_niches: ["Rust", "TypeScript", "Tauri", "DevTools", "Systems", "Security"],
      time_window_hours: 72,
      min_momentum: 35,
      min_convergence: 1,
      darwin_min_momentum: 60,
      darwin_max_absorb: 8,
      source_weights: {
        github_trending: 1.5,
        hackernews_api: 1.4,
        lobsters_rss: 1.35,
        devto_api: 1.2,
        google_trends_rss: 0.7,
      },
    },
  },
  {
    id: "all_balanced",
    label: "All Signals (Balanced)",
    desc: "Equal calibration across every enabled collector",
    patch: {
      time_window_hours: 48,
      min_momentum: 0,
      min_convergence: 1,
      exclude_keywords: [],
      darwin_min_momentum: 55,
      darwin_max_absorb: 10,
      max_clusters: 32,
      source_weights: {},
    },
  },
];

const WEIGHTABLE_SOURCES: Array<{ id: string; label: string }> = [
  { id: "hackernews_api", label: "Hacker News" },
  { id: "github_trending", label: "GitHub Rising" },
  { id: "huggingface_papers", label: "HuggingFace Papers" },
  { id: "reddit_json", label: "Reddit" },
  { id: "google_trends_rss", label: "Google Trends" },
  { id: "arxiv_rss", label: "arXiv" },
  { id: "producthunt_rss", label: "Product Hunt" },
  { id: "wikipedia_pageviews", label: "Wikipedia Spikes" },
  { id: "bluesky_trends", label: "Bluesky" },
  { id: "devto_api", label: "Dev.to" },
];

const SparklineSvg: React.FC<{ points: number[]; color: string }> = ({ points, color }) => {
  const w = 96;
  const h = 28;
  // Never fabricate a fake upward curve on first-seen clusters: render an honest single-point baseline!
  if (!points || points.length < 2) {
    const val = Math.max(0, Math.min(100, points?.[0] ?? 50));
    const y = h - (val / 100) * (h - 6) - 3;
    return (
      <svg width={w} height={h} viewBox={`0 0 ${w} ${h}`} className="shrink-0 overflow-visible">
        <line
          x1="4"
          y1={y.toFixed(1)}
          x2={(w - 8).toFixed(1)}
          y2={y.toFixed(1)}
          stroke={color}
          strokeWidth="1.5"
          strokeDasharray="3 3"
          opacity="0.5"
        />
        <circle cx={(w - 6).toFixed(1)} cy={y.toFixed(1)} r="3" fill={color} />
      </svg>
    );
  }
  const vals = points;
  const max = Math.max(100, ...vals);
  const min = Math.min(0, ...vals);
  const span = Math.max(1, max - min);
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
    handoffToStoryboard,
    handoffToTask,
    launchAiPrompt,
    publishFlowThread,
    pushToast,
  } = usePulse();

  const [activeTab, setActiveTab] = useState<"clusters" | "signals" | "collectors">("clusters");
  const [categoryFilter, setCategoryFilter] = useState("all");
  const [stageFilter, setStageFilter] = useState("all");
  const [searchQuery, setSearchQuery] = useState("");
  const [sortBy, setSortBy] = useState<"momentum" | "velocity" | "convergence" | "opportunity" | "signals">("momentum");
  const [selectedClusterId, setSelectedClusterId] = useState<string | null>(null);
  const [synthesizingId, setSynthesizingId] = useState<string | null>(null);
  const [synthesizingAll, setSynthesizingAll] = useState(false);
  const [absorbingAll, setAbsorbingAll] = useState(false);
  const [clusterGridRef] = useAutoAnimate<HTMLDivElement>({ duration: 240, easing: "ease-out" });
  const [platformFilter, setPlatformFilter] = useState<string>("all");
  const [newNiche, setNewNiche] = useState("");
  const [newExclude, setNewExclude] = useState("");
  const [customizeOpen, setCustomizeOpen] = useState(false);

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
  const settings: TrendSettings = {
    auto_sync_enabled: true,
    sync_interval_mins: 180,
    auto_ai_synthesize: true,
    auto_absorb_darwin: true,
    ai_engine: "auto",
    focus_niches: ["AI", "Rust", "Creator Tools", "Automation"],
    geo: "US",
    time_window_hours: 48,
    min_momentum: 0,
    min_convergence: 1,
    exclude_keywords: [],
    darwin_min_momentum: 55,
    darwin_max_absorb: 10,
    max_clusters: 32,
    source_weights: {},
    ...(trendDashboard?.settings ?? {}),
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

  const handleDeepResearchTopic = (topic: string) => {
    const detail = { query: topic, autoRun: true };
    sessionStorage.setItem(
      "pulse:pending_darwin_stage",
      JSON.stringify({ mode: "research", ...detail })
    );
    setSection("darwin");
    window.setTimeout(() => {
      window.dispatchEvent(new CustomEvent("pulse:darwin-deep-research", { detail }));
    }, 90);
  };

  const handleAbsorbTopBreakouts = async () => {
    const targets = filteredClusters.slice(0, 8);
    if (targets.length === 0) return;
    setAbsorbingAll(true);
    try {
      for (const c of targets) {
        await api.darwinAbsorbTrendCluster(c.id);
      }
      await refreshDarwin();
      pushToast(
        `Absorbed top ${targets.length} trend clusters into DARWIN's "Trends & Signals" Knowledge Vault!`,
        "success"
      );
    } catch (err) {
      pushToast(`Bulk DARWIN absorption error: ${String(err)}`, "error");
    } finally {
      setAbsorbingAll(false);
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

  const platformMatrix = useMemo(() => {
    const map = new Map<string, { count: number; velSum: number; peakEng: number }>();
    for (const s of signals) {
      const cur = map.get(s.source_name) ?? { count: 0, velSum: 0, peakEng: 0 };
      cur.count += 1;
      cur.velSum += s.velocity_score;
      cur.peakEng = Math.max(cur.peakEng, s.engagement_score);
      map.set(s.source_name, cur);
    }
    return Array.from(map.entries())
      .map(([name, v]) => ({
        name,
        count: v.count,
        avgVel: Math.round(v.velSum / Math.max(1, v.count)),
        peakEng: Math.round(v.peakEng),
      }))
      .sort((a, b) => b.count - a.count || b.avgVel - a.avgVel)
      .slice(0, 10);
  }, [signals]);

  const maxPlatformCount = Math.max(1, ...platformMatrix.map((p) => p.count));

  const risingEntities = useMemo(() => {
    const counts = new Map<string, { count: number; score: number }>();
    for (const c of clusters) {
      for (const kw of c.keywords) {
        const key = kw.trim();
        if (key.length < 2) continue;
        const cur = counts.get(key) ?? { count: 0, score: 0 };
        cur.count += 1;
        cur.score += c.momentum_score;
        counts.set(key, cur);
      }
    }
    return Array.from(counts.entries())
      .map(([term, v]) => ({ term, count: v.count, score: Math.round(v.score / Math.max(1, v.count)) }))
      .sort((a, b) => b.count - a.count || b.score - a.score)
      .slice(0, 16);
  }, [clusters]);

  const filteredClusters = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return [...clusters]
      .filter((c) => {
        if (categoryFilter !== "all" && c.category !== categoryFilter) return false;
        if (stageFilter !== "all" && c.stage !== stageFilter) return false;
        if (
          platformFilter !== "all" &&
          !c.sources.some((s) => s.toLowerCase().includes(platformFilter.toLowerCase()))
        ) {
          return false;
        }
        if (!q) return true;
        return (
          c.topic.toLowerCase().includes(q) ||
          c.top_signal_title.toLowerCase().includes(q) ||
          c.ai_summary.toLowerCase().includes(q) ||
          c.why_trending.toLowerCase().includes(q) ||
          c.keywords.some((k) => k.toLowerCase().includes(q)) ||
          c.sources.some((s) => s.toLowerCase().includes(q))
        );
      })
      .sort((a, b) => {
        if (sortBy === "velocity") return b.velocity_delta_pct - a.velocity_delta_pct || b.momentum_score - a.momentum_score;
        if (sortBy === "convergence") return b.convergence_count - a.convergence_count || b.momentum_score - a.momentum_score;
        if (sortBy === "opportunity") return b.opportunity_score - a.opportunity_score || b.momentum_score - a.momentum_score;
        if (sortBy === "signals") return b.signal_count - a.signal_count || b.momentum_score - a.momentum_score;
        return b.momentum_score - a.momentum_score;
      });
  }, [categoryFilter, clusters, platformFilter, searchQuery, sortBy, stageFilter]);

  const selectedCluster = useMemo(
    () => (selectedClusterId ? clusters.find((c) => c.id === selectedClusterId) ?? null : null),
    [clusters, selectedClusterId]
  );

  // Match all underlying cross-source live signals belonging to a cluster for the Deep Intelligence Dossier
  const matchClusterSignals = (cluster: TrendCluster): TrendSignal[] => {
    const topicLc = cluster.topic.toLowerCase();
    const kws = new Set(cluster.keywords.map((k) => k.toLowerCase()));
    const urls = new Set(cluster.sample_urls);
    return signals
      .filter((s) => {
        if (s.cluster_id === cluster.id) return true;
        if (urls.has(s.url) || s.url === cluster.top_signal_url) return true;
        if (s.title.toLowerCase().includes(topicLc)) return true;
        let overlap = 0;
        for (const sk of s.keywords) {
          if (kws.has(sk.toLowerCase())) overlap += 1;
        }
        return overlap >= 2;
      })
      .sort((a, b) => b.velocity_score - a.velocity_score || b.engagement_score - a.engagement_score);
  };

  const selectedClusterSignals = useMemo(
    () => (selectedCluster ? matchClusterSignals(selectedCluster) : []),
    [selectedCluster, signals]
  );

  const selectedSourceBreakdown = useMemo(() => {
    const map = new Map<string, { count: number; avgVel: number; topEng: number }>();
    for (const s of selectedClusterSignals) {
      const cur = map.get(s.source_name) ?? { count: 0, avgVel: 0, topEng: 0 };
      cur.count += 1;
      cur.avgVel += s.velocity_score;
      cur.topEng = Math.max(cur.topEng, s.engagement_score);
      map.set(s.source_name, cur);
    }
    return Array.from(map.entries())
      .map(([name, v]) => ({
        name,
        count: v.count,
        avgVel: Math.round(v.avgVel / Math.max(1, v.count)),
        topEng: Math.round(v.topEng),
      }))
      .sort((a, b) => b.count - a.count || b.avgVel - a.avgVel);
  }, [selectedClusterSignals]);

  const engineOptions: HoloSelectOption[] = useMemo(
    () =>
      AI_ENGINES.map((e) => ({
        value: e.id,
        label: e.label,
        dotColor: e.id === "auto" || e.id === "local" ? "#34D399" : "#22D3EE",
      })),
    []
  );

  const cadenceOptions: HoloSelectOption[] = useMemo(
    () => [
      { value: "0", label: "Auto-Sync: Off", dotColor: "#64748B" },
      { value: "30", label: "Auto: Every 30m", dotColor: "#34D399" },
      { value: "60", label: "Auto: Every 1h", dotColor: "#22D3EE" },
      { value: "180", label: "Auto: Every 3h", dotColor: "#22D3EE" },
      { value: "360", label: "Auto: Every 6h", dotColor: "#818CF8" },
      { value: "720", label: "Auto: Every 12h", dotColor: "#818CF8" },
      { value: "1440", label: "Auto: Daily", dotColor: "#A78BFA" },
    ],
    []
  );

  const sortOptions: HoloSelectOption[] = useMemo(
    () => [
      { value: "momentum", label: "Sort: Breakout Momentum", dotColor: "#FB7185" },
      { value: "velocity", label: "Sort: Velocity Surge (+Δ%)", dotColor: "#34D399" },
      { value: "convergence", label: "Sort: Cross-Source Convergence", dotColor: "#22D3EE" },
      { value: "opportunity", label: "Sort: AI Opportunity Score", dotColor: "#FBBF24" },
      { value: "signals", label: "Sort: Most Signals", dotColor: "#A78BFA" },
    ],
    []
  );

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
              <h1 className="text-[15.5px] font-bold tracking-tight">
                <HyperText as="span" duration={420}>
                  Autonomous Trends Radar
                </HyperText>
              </h1>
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
          <HoloSelect
            value={settings.ai_engine}
            options={engineOptions}
            onChange={(val) => void handleUpdateSettings({ ai_engine: val })}
            size="sm"
            menuMinWidth={210}
            className="rounded-xl"
            title="Select Local GPU or Cloud AI API for Trend Synthesis"
            ariaLabel="Trend AI Synthesis Engine"
          />

          {/* Auto-Sync Cadence */}
          <HoloSelect
            value={String(settings.auto_sync_enabled ? settings.sync_interval_mins : 0)}
            options={cadenceOptions}
            onChange={(val) => {
              const mins = Number(val);
              void handleUpdateSettings({
                auto_sync_enabled: mins > 0,
                sync_interval_mins: mins > 0 ? mins : settings.sync_interval_mins,
              });
            }}
            size="sm"
            menuMinWidth={170}
            className="rounded-xl"
            title="Background Tokio Auto-Sweep schedule"
            ariaLabel="Auto-Sync Cadence"
          />

          <button
            type="button"
            data-noca-label="Absorb Top Trends to DARWIN"
            disabled={absorbingAll || filteredClusters.length === 0}
            onClick={() => void handleAbsorbTopBreakouts()}
            className="h-8 px-3 rounded-xl border text-[11.5px] font-semibold flex items-center gap-1.5 cursor-pointer transition-colors disabled:opacity-40"
            style={{
              backgroundColor: "rgba(34, 211, 238, 0.12)",
              borderColor: "rgba(34, 211, 238, 0.35)",
              color: "#67E8F9",
            }}
            title="Absorb top filtered breakout clusters into DARWIN Knowledge Vault"
          >
            <Brain className="w-3.5 h-3.5" />
            {absorbingAll ? "Absorbing..." : "Feed DARWIN"}
          </button>

          <button
            type="button"
            data-noca-label="AI Synthesize Trends"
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

          <GlareHover
            borderRadius="12px"
            glareColor="#a5f3fc"
            glareOpacity={0.38}
            variant="streak"
          >
            <button
              type="button"
              data-noca-label="Run Trend Sweep"
              disabled={trendsSweeping}
              onClick={() => void handleRunSweep()}
              className="holo-cta h-8 px-3.5 rounded-xl text-[11.5px] font-semibold flex items-center gap-1.5 cursor-pointer transition-all disabled:opacity-60"
            >
              <RefreshCw className={`w-3.5 h-3.5 ${trendsSweeping ? "animate-spin" : ""}`} />
              {trendsSweeping ? "Sweeping Sources..." : "Run Trend Sweep"}
            </button>
          </GlareHover>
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
                numValue: trendDashboard?.total_signals_24h ?? 0,
                value: (trendDashboard?.total_signals_24h ?? 0).toLocaleString(),
                sub: `${signals.length} in 48h window`,
                color: "#22D3EE",
                icon: <Activity className="w-4 h-4" />,
              },
              {
                label: "Breakout Spikes",
                numValue: trendDashboard?.breakout_count ?? 0,
                value: (trendDashboard?.breakout_count ?? 0).toLocaleString(),
                sub: "High-velocity topics",
                color: "#FB7185",
                icon: <Flame className="w-4 h-4" />,
              },
              {
                label: "Convergences",
                numValue: trendDashboard?.convergence_count ?? 0,
                value: (trendDashboard?.convergence_count ?? 0).toLocaleString(),
                sub: "2+ platforms agree",
                color: "#34D399",
                icon: <Zap className="w-4 h-4" />,
              },
              {
                label: "Active Collectors",
                numValue: null as number | null,
                value: `${sources.filter((s) => s.enabled).length}/${sources.length}`,
                sub: trendDashboard?.last_sweep_at
                  ? `Last ${trendDashboard.last_sweep_at.slice(11, 16)} UTC`
                  : "Ready to sweep",
                color: "#A5B4FC",
                icon: <Radio className="w-4 h-4" />,
              },
            ].map((kpi) => (
              <SpotlightCard
                key={kpi.label}
                data-gsap-stagger
                spotlightColor={kpi.color}
                intensity={0.14}
                borderGlow={0.55}
                proximity={64}
                className="p-3.5 rounded-2xl flex flex-col justify-between gap-2"
              >
                <div className="flex items-center justify-between">
                  <span className="text-[10.5px] font-medium" style={{ color: "var(--text-muted)" }}>
                    {kpi.label}
                  </span>
                  <span style={{ color: kpi.color }}>{kpi.icon}</span>
                </div>
                <div>
                  <div className="text-2xl font-bold font-mono leading-none" style={{ color: kpi.color }}>
                    {kpi.numValue !== null ? <NumberTicker value={kpi.numValue} /> : kpi.value}
                  </div>
                  <div className="text-[10px] mt-1 truncate" style={{ color: "var(--text-muted)" }}>
                    {kpi.sub}
                  </div>
                </div>
              </SpotlightCard>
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

        {/* PLATFORM INTELLIGENCE MATRIX + RISING ENTITY PULSE CLOUD */}
        {(platformMatrix.length > 0 || risingEntities.length > 0) && (
          <div className="grid grid-cols-1 xl:grid-cols-12 gap-3.5">
            <div
              className="xl:col-span-7 p-3.5 rounded-2xl border space-y-2.5"
              style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
            >
              <div className="flex items-center justify-between">
                <span className="text-[11px] font-bold uppercase tracking-wider text-cyan-300 flex items-center gap-1.5">
                  <Layers className="w-3.5 h-3.5" />
                  Live Platform Convergence Heatbars
                </span>
                {platformFilter !== "all" && (
                  <button
                    type="button"
                    onClick={() => setPlatformFilter("all")}
                    className="text-[10px] font-mono text-cyan-300 hover:underline cursor-pointer"
                  >
                    Clear filter ({platformFilter})
                  </button>
                )}
              </div>
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-x-4 gap-y-1.5">
                {platformMatrix.map((pm) => {
                  const pct = Math.max(10, Math.round((pm.count / maxPlatformCount) * 100));
                  const active = platformFilter === pm.name;
                  return (
                    <button
                      key={pm.name}
                      type="button"
                      onClick={() => setPlatformFilter(active ? "all" : pm.name)}
                      className={`text-left space-y-0.5 p-1 rounded-lg transition-colors cursor-pointer ${
                        active ? "bg-cyan-500/16 ring-1 ring-cyan-400/40" : "hover:bg-white/5"
                      }`}
                    >
                      <div className="flex items-center justify-between text-[10.5px]">
                        <span className="font-medium truncate max-w-[165px]">{pm.name}</span>
                        <span className="font-mono text-[9.5px] text-cyan-300 shrink-0">
                          {pm.count} sig · Vel {pm.avgVel}
                        </span>
                      </div>
                      <div className="h-1.5 rounded-full bg-white/8 overflow-hidden">
                        <div
                          className="h-full rounded-full"
                          style={{
                            width: `${pct}%`,
                            background: "linear-gradient(90deg, #06B6D4, #34D399)",
                          }}
                        />
                      </div>
                    </button>
                  );
                })}
              </div>
            </div>

            <div
              className="xl:col-span-5 p-3.5 rounded-2xl border space-y-2.5"
              style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
            >
              <div className="flex items-center justify-between">
                <span className="text-[11px] font-bold uppercase tracking-wider text-emerald-300 flex items-center gap-1.5">
                  <Sparkles className="w-3.5 h-3.5" />
                  Rising Entities &amp; One-Click Deep Research
                </span>
                <span className="text-[9.5px] font-mono opacity-60">Click to filter · 🌐 research</span>
              </div>
              <div className="flex flex-wrap gap-1.5">
                {risingEntities.map((ent) => (
                  <div
                    key={ent.term}
                    className="inline-flex items-center rounded-lg border border-cyan-500/25 bg-cyan-500/8 overflow-hidden"
                  >
                    <button
                      type="button"
                      onClick={() => setSearchQuery(ent.term)}
                      className="px-2 py-1 text-[10.5px] font-medium text-cyan-200 hover:bg-cyan-500/20 cursor-pointer flex items-center gap-1"
                    >
                      <span>#{ent.term}</span>
                      <span className="font-mono text-[9px] opacity-65">{ent.count}</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => handleDeepResearchTopic(ent.term)}
                      className="px-1.5 py-1 border-l border-cyan-500/20 text-emerald-300 hover:bg-emerald-500/20 cursor-pointer"
                      title={`Run DARWIN Deep Research (OpenClaw + Web) on "${ent.term}"`}
                    >
                      <Globe className="w-3 h-3" />
                    </button>
                  </div>
                ))}
              </div>
            </div>
          </div>
        )}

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
              data-noca-label="Customize Trends Radar"
              onClick={() => setCustomizeOpen((v) => !v)}
              className={`flex items-center gap-1 px-2.5 py-1 rounded-lg border text-[10.5px] font-semibold cursor-pointer transition-colors ${
                customizeOpen
                  ? "bg-cyan-500/20 text-cyan-200 border-cyan-400/45"
                  : "hover:bg-white/5"
              }`}
              style={{
                borderColor: customizeOpen ? undefined : "var(--border-subtle)",
                color: customizeOpen ? undefined : "var(--text-secondary)",
              }}
            >
              <SlidersHorizontal className="w-3 h-3 text-cyan-400" />
              Customize Radar
            </button>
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

        {/* COLLAPSIBLE RADAR CUSTOMIZATION & DARWIN SYNERGY STUDIO */}
        <AnimatePresence>
          {customizeOpen && (
            <motion.div
              initial={{ opacity: 0, height: 0 }}
              animate={{ opacity: 1, height: "auto" }}
              exit={{ opacity: 0, height: 0 }}
              transition={springs.snappy}
              className="overflow-hidden"
            >
              <div
                className="p-4 rounded-2xl border space-y-4"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "rgba(34, 211, 238, 0.28)" }}
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2">
                    <SlidersHorizontal className="w-4 h-4 text-cyan-400" />
                    <span className="text-[12.5px] font-bold">Trends Radar Calibration &amp; DARWIN Brain Synergy</span>
                  </div>
                  <button
                    type="button"
                    onClick={() => void handleRunSweep()}
                    disabled={trendsSweeping}
                    className="px-3 py-1 rounded-xl bg-cyan-500/20 border border-cyan-400/45 text-cyan-200 text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer hover:bg-cyan-500/30 disabled:opacity-50"
                  >
                    <RefreshCw className={`w-3 h-3 ${trendsSweeping ? "animate-spin" : ""}`} />
                    Apply &amp; Resweep Now
                  </button>
                </div>

                {/* 1-Click Radar Presets */}
                <div className="space-y-1.5">
                  <div className="text-[10px] font-bold uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
                    1-Click Radar Presets
                  </div>
                  <div className="grid grid-cols-2 lg:grid-cols-4 gap-2">
                    {RADAR_PRESETS.map((preset) => (
                      <button
                        key={preset.id}
                        type="button"
                        onClick={async () => {
                          await handleUpdateSettings(preset.patch);
                          pushToast(`Applied "${preset.label}" Radar preset — run a sweep to recalibrate clusters!`, "success");
                        }}
                        className="p-2.5 rounded-xl border text-left hover:border-cyan-400/50 hover:bg-cyan-500/8 cursor-pointer transition-colors"
                        style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                      >
                        <div className="text-[11.5px] font-bold text-cyan-200">{preset.label}</div>
                        <div className="text-[10px] mt-0.5 leading-snug" style={{ color: "var(--text-muted)" }}>
                          {preset.desc}
                        </div>
                      </button>
                    ))}
                  </div>
                </div>

                {/* Signal Calibration Controls + DARWIN Quality Gate */}
                <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-4 gap-3 text-[11px]">
                  <label className="space-y-1">
                    <span className="font-semibold block" style={{ color: "var(--text-secondary)" }}>
                      Signal Time Window
                    </span>
                    <select
                      value={settings.time_window_hours ?? 48}
                      onChange={(e) => void handleUpdateSettings({ time_window_hours: Number(e.target.value) })}
                      className="w-full h-8 px-2.5 rounded-xl border outline-none cursor-pointer"
                      style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                    >
                      <option value={12}>Last 12 hours (Breaking)</option>
                      <option value={24}>Last 24 hours (Daily)</option>
                      <option value={48}>Last 48 hours (Default)</option>
                      <option value={72}>Last 72 hours (3 Days)</option>
                      <option value={168}>Last 7 days (Weekly)</option>
                    </select>
                  </label>

                  <label className="space-y-1">
                    <div className="flex justify-between font-semibold" style={{ color: "var(--text-secondary)" }}>
                      <span>Min Cluster Momentum</span>
                      <span className="font-mono text-cyan-300">{Math.round(settings.min_momentum ?? 0)}</span>
                    </div>
                    <input
                      type="range"
                      min={0}
                      max={80}
                      step={5}
                      value={settings.min_momentum ?? 0}
                      onChange={(e) => void handleUpdateSettings({ min_momentum: Number(e.target.value) })}
                      className="w-full accent-cyan-400 cursor-pointer"
                    />
                  </label>

                  <label className="space-y-1">
                    <span className="font-semibold block" style={{ color: "var(--text-secondary)" }}>
                      Min Source Convergence
                    </span>
                    <select
                      value={settings.min_convergence ?? 1}
                      onChange={(e) => void handleUpdateSettings({ min_convergence: Number(e.target.value) })}
                      className="w-full h-8 px-2.5 rounded-xl border outline-none cursor-pointer"
                      style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                    >
                      <option value={1}>1+ Sources (All Valid Topics)</option>
                      <option value={2}>2+ Converging Sources (Verified)</option>
                      <option value={3}>3+ Converging Sources (Mega Breakouts)</option>
                    </select>
                  </label>

                  <label className="space-y-1">
                    <div className="flex justify-between font-semibold" style={{ color: "var(--text-secondary)" }}>
                      <span>DARWIN Absorb Gate</span>
                      <span className="font-mono text-emerald-300">
                        ≥{Math.round(settings.darwin_min_momentum ?? 55)} · max {settings.darwin_max_absorb ?? 10}
                      </span>
                    </div>
                    <div className="flex items-center gap-2">
                      <input
                        type="range"
                        min={20}
                        max={90}
                        step={5}
                        value={settings.darwin_min_momentum ?? 55}
                        onChange={(e) =>
                          void handleUpdateSettings({ darwin_min_momentum: Number(e.target.value) })
                        }
                        className="flex-1 accent-emerald-400 cursor-pointer"
                        title="Minimum cluster momentum score required before auto-absorbing into DARWIN 3D Brain"
                      />
                      <input
                        type="number"
                        min={1}
                        max={30}
                        value={settings.darwin_max_absorb ?? 10}
                        onChange={(e) =>
                          void handleUpdateSettings({
                            darwin_max_absorb: Math.max(1, Math.min(30, Number(e.target.value) || 10)),
                          })
                        }
                        className="w-14 h-7 px-2 rounded-lg border font-mono text-center outline-none"
                        style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                        title="Max trend stars absorbed into DARWIN per sweep"
                      />
                    </div>
                  </label>
                </div>

                {/* Excluded Keywords Blocklist */}
                <div className="flex flex-wrap items-center gap-2 pt-1">
                  <span className="text-[10.5px] font-semibold uppercase tracking-wider shrink-0 text-rose-300/85">
                    Exclude Keywords (Noise Blocklist):
                  </span>
                  {(settings.exclude_keywords ?? []).map((kw) => (
                    <span
                      key={kw}
                      className="inline-flex items-center gap-1 px-2 py-0.5 rounded-lg text-[10.5px] bg-rose-500/14 text-rose-200 border border-rose-500/30"
                    >
                      {kw}
                      <button
                        type="button"
                        onClick={() =>
                          void handleUpdateSettings({
                            exclude_keywords: (settings.exclude_keywords ?? []).filter((x) => x !== kw),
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
                      const clean = newExclude.trim();
                      const cur = settings.exclude_keywords ?? [];
                      if (!clean || cur.includes(clean)) return;
                      void handleUpdateSettings({ exclude_keywords: [...cur, clean] });
                      setNewExclude("");
                    }}
                    className="inline-flex items-center gap-1"
                  >
                    <input
                      value={newExclude}
                      onChange={(e) => setNewExclude(e.target.value)}
                      placeholder="+ Block keyword..."
                      className="h-6 w-32 px-2 rounded-lg border text-[11px] outline-none"
                      style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                    />
                  </form>
                </div>

                {/* Source Weight Boosters */}
                <div className="space-y-1.5 pt-1">
                  <div className="text-[10px] font-bold uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
                    Collector Weight Multipliers (0.5× Mute → 2.0× Priority Boost)
                  </div>
                  <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-5 gap-2">
                    {WEIGHTABLE_SOURCES.map((src) => {
                      const weight = settings.source_weights?.[src.id] ?? 1.0;
                      return (
                        <div
                          key={src.id}
                          className="px-2.5 py-1.5 rounded-xl border space-y-1"
                          style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                        >
                          <div className="flex items-center justify-between text-[10px]">
                            <span className="truncate font-medium">{src.label}</span>
                            <span className="font-mono text-cyan-300">{weight.toFixed(1)}×</span>
                          </div>
                          <input
                            type="range"
                            min={0.5}
                            max={2.0}
                            step={0.1}
                            value={weight}
                            onChange={(e) =>
                              void handleUpdateSettings({
                                source_weights: {
                                  ...(settings.source_weights ?? {}),
                                  [src.id]: Number(e.target.value),
                                },
                              })
                            }
                            className="w-full h-1 accent-cyan-400 cursor-pointer"
                          />
                        </div>
                      );
                    })}
                  </div>
                </div>
              </div>
            </motion.div>
          )}
        </AnimatePresence>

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
                <HoloSelect
                  value={sortBy}
                  options={sortOptions}
                  onChange={(val) =>
                    setSortBy(
                      val as "momentum" | "velocity" | "convergence" | "opportunity" | "signals"
                    )
                  }
                  size="sm"
                  menuMinWidth={220}
                  className="rounded-xl"
                  title="Sort breakout clusters"
                  ariaLabel="Sort breakout clusters"
                />
              )}
            </div>
          )}
        </div>

        {/* CATEGORY & LIFECYCLE STAGE FILTER PILLS */}
        {activeTab !== "collectors" && (
          <div className="flex flex-wrap items-center justify-between gap-2">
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

            {activeTab === "clusters" && (
              <div className="flex items-center gap-1 flex-wrap">
                {[
                  { id: "all", label: "All Stages", color: "#94A3B8" },
                  { id: "breakout", label: "Breakout", color: "#FB7185" },
                  { id: "accelerating", label: "Accelerating", color: "#22D3EE" },
                  { id: "peaking", label: "Peaking", color: "#FBBF24" },
                  { id: "steady", label: "Steady", color: "#94A3B8" },
                ].map((st) => {
                  const act = stageFilter === st.id;
                  return (
                    <button
                      key={st.id}
                      type="button"
                      onClick={() => setStageFilter(st.id)}
                      className="px-2 py-0.5 rounded-md border text-[10px] font-semibold cursor-pointer transition-colors"
                      style={{
                        backgroundColor: act ? `${st.color}22` : "transparent",
                        borderColor: act ? `${st.color}66` : "var(--border-subtle)",
                        color: act ? st.color : "var(--text-muted)",
                      }}
                    >
                      {st.label}
                    </button>
                  );
                })}
              </div>
            )}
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
              <div ref={clusterGridRef} className="grid grid-cols-1 lg:grid-cols-2 gap-3.5">
                {filteredClusters.map((cluster) => {
                  const st = stageStyle(cluster.stage);
                  const isSynthBusy = synthesizingId === cluster.id;
                  const evidenceSignals = matchClusterSignals(cluster).slice(0, 2);
                  const leadExcerpt =
                    evidenceSignals.find((s) => s.summary && s.summary.trim().length > 35)?.summary ?? "";
                  return (
                    <MagicCard
                      key={cluster.id}
                      data-gsap-stagger
                      gradientFrom={st.text}
                      gradientTo="#22d3ee"
                      gradientColor="rgba(34, 211, 238, 0.11)"
                      gradientSize={260}
                      className="rounded-2xl"
                      innerClassName="p-4 flex flex-col justify-between gap-3"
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
                            <div className="flex items-center justify-between gap-2">
                              <h3
                                onClick={() => setSelectedClusterId(cluster.id)}
                                className="text-[14.5px] font-bold leading-snug cursor-pointer hover:text-cyan-300 transition-colors"
                              >
                                {cluster.topic}
                              </h3>
                            </div>
                          </div>

                          <div className="flex flex-col items-end gap-1 shrink-0">
                            <div className="flex items-baseline gap-1.5">
                              <span className="text-[18px] font-bold font-mono" style={{ color: st.text }}>
                                {Math.round(cluster.momentum_score)}
                              </span>
                              {(() => {
                                const vb = formatVelocityBadge(cluster.velocity_delta_pct, cluster.sparkline);
                                return (
                                  <span className="text-[10px] font-mono font-semibold" style={{ color: vb.color }}>
                                    {vb.text}
                                  </span>
                                );
                              })()}
                            </div>
                            <SparklineSvg points={cluster.sparkline} color={st.text} />
                          </div>
                        </div>

                        {/* Dual Velocity & Opportunity Gauges */}
                        <div className="grid grid-cols-2 gap-2">
                          <div className="space-y-0.5">
                            <div className="flex justify-between text-[9.5px] font-mono" style={{ color: "var(--text-muted)" }}>
                              <span>MOMENTUM</span>
                              <span style={{ color: st.text }}>{Math.round(cluster.momentum_score)}/100</span>
                            </div>
                            <div className="h-1 rounded-full bg-white/10 overflow-hidden">
                              <div
                                className="h-full rounded-full"
                                style={{
                                  width: `${Math.min(100, Math.round(cluster.momentum_score))}%`,
                                  backgroundColor: st.text,
                                }}
                              />
                            </div>
                          </div>
                          <div className="space-y-0.5">
                            <div className="flex justify-between text-[9.5px] font-mono" style={{ color: "var(--text-muted)" }}>
                              <span>OPPORTUNITY</span>
                              <span className="text-emerald-400">{Math.round(cluster.opportunity_score)}/100</span>
                            </div>
                            <div className="h-1 rounded-full bg-white/10 overflow-hidden">
                              <div
                                className="h-full rounded-full bg-emerald-400"
                                style={{ width: `${Math.min(100, Math.round(cluster.opportunity_score))}%` }}
                              />
                            </div>
                          </div>
                        </div>

                        {/* Clickable Dominant Keywords */}
                        {cluster.keywords.length > 0 && (
                          <div className="flex items-center gap-1 flex-wrap">
                            {cluster.keywords.slice(0, 6).map((kw) => (
                              <button
                                key={kw}
                                type="button"
                                onClick={() => setSearchQuery(kw)}
                                className="px-1.5 py-0.5 rounded-md text-[9.5px] font-mono bg-cyan-500/8 text-cyan-300/90 border border-cyan-500/20 hover:bg-cyan-500/20 cursor-pointer"
                                title={`Filter trends by "${kw}"`}
                              >
                                #{kw}
                              </button>
                            ))}
                          </div>
                        )}

                        {/* Top Lead Signal & Extracted Evidence Preview */}
                        <div className="space-y-1.5">
                          <button
                            type="button"
                            onClick={() => void openBrowserUrl(cluster.top_signal_url, cluster.topic)}
                            className="w-full text-left px-2.5 py-1.5 rounded-xl border hover:border-cyan-500/40 cursor-pointer flex items-center justify-between gap-2"
                            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                          >
                            <span className="text-[11.5px] font-medium truncate">{cluster.top_signal_title}</span>
                            <ExternalLink className="w-3 h-3 text-cyan-400 shrink-0" />
                          </button>
                          {leadExcerpt && !cluster.ai_summary && (
                            <p
                              className="text-[11px] leading-relaxed line-clamp-2 px-1"
                              style={{ color: "var(--text-secondary)" }}
                            >
                              {leadExcerpt}
                            </p>
                          )}
                          {evidenceSignals.length > 1 && (
                            <div className="space-y-1">
                              {evidenceSignals.slice(1).map((ev) => (
                                <button
                                  key={ev.id}
                                  type="button"
                                  onClick={() => void openBrowserUrl(ev.url, ev.title)}
                                  className="w-full text-left px-2 py-1 rounded-lg bg-white/[0.03] hover:bg-cyan-500/10 flex items-center justify-between gap-2 text-[10.5px] cursor-pointer transition-colors"
                                >
                                  <span className="truncate flex items-center gap-1.5">
                                    <span className="px-1.5 py-0.2 rounded bg-cyan-500/15 text-cyan-300 text-[9px] font-mono shrink-0">
                                      {ev.source_name}
                                    </span>
                                    <span className="truncate opacity-80">{ev.title}</span>
                                  </span>
                                  <span className="font-mono text-[9.5px] text-emerald-400 shrink-0">
                                    Vel {Math.round(ev.velocity_score)}
                                  </span>
                                </button>
                              ))}
                            </div>
                          )}
                        </div>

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
                            {cluster.recommended_action && (
                              <div
                                className="px-2.5 py-1.5 rounded-lg border text-[10.5px] flex items-start gap-1.5"
                                style={{
                                  backgroundColor: "rgba(34, 211, 238, 0.08)",
                                  borderColor: "rgba(34, 211, 238, 0.25)",
                                  color: "#CFFAFE",
                                }}
                              >
                                <Target className="w-3 h-3 text-cyan-400 shrink-0 mt-0.5" />
                                <span>{cluster.recommended_action}</span>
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
                          onClick={() => setSelectedClusterId(cluster.id)}
                          className="flex items-center gap-1 px-2.5 py-1 rounded-lg text-[10.5px] font-bold cursor-pointer bg-cyan-500/15 text-cyan-300 border border-cyan-500/35 hover:bg-cyan-500/25"
                          title="Inspect full multi-source dossier, signals & copyable viral hooks"
                        >
                          <Gauge className="w-3 h-3" />
                          Inspect Brief
                          <ChevronRight className="w-3 h-3" />
                        </button>
                        <button
                          type="button"
                          onClick={() => handleDeepResearchTopic(cluster.topic)}
                          className="flex items-center gap-1 px-2.5 py-1 rounded-lg text-[10.5px] font-semibold cursor-pointer"
                          style={{
                            backgroundColor: "rgba(56, 189, 248, 0.14)",
                            color: "#7DD3FC",
                            border: "1px solid rgba(56, 189, 248, 0.35)",
                          }}
                          title="Launch DARWIN Deep Research (OpenClaw + Multi-Source Web) on this trend"
                        >
                          <Globe className="w-3 h-3" />
                          Deep Research
                        </button>
                        <button
                          type="button"
                          onClick={() => void handleAbsorbClusterIntoDarwin(cluster)}
                          className="flex items-center gap-1 px-2 py-1 rounded-lg text-[10.5px] font-semibold cursor-pointer"
                          style={{
                            backgroundColor: "rgba(52, 211, 153, 0.14)",
                            color: "#34D399",
                            border: "1px solid rgba(52, 211, 153, 0.35)",
                          }}
                          title="Absorb into DARWIN Constellation Brain"
                        >
                          <Brain className="w-3 h-3" />
                          DARWIN
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            void handoffToStoryboard({
                              title: `Trend Brief · ${cluster.topic}`,
                              cardType: "script",
                              body: `${cluster.ai_summary || cluster.top_signal_title}\n\nCatalyst: ${cluster.why_trending}\n\nAngles:\n${cluster.creative_angles.map((a, i) => `${i + 1}. ${a}`).join("\n")}\n\nSource: ${cluster.top_signal_url}`,
                              dataJson: {
                                hook: cluster.creative_angles[0] || cluster.top_signal_title,
                              },
                              openBoard: true,
                            })
                          }
                          className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[10.5px] cursor-pointer hover:bg-white/5"
                          style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                          title="Pin structured trend brief card onto your active Storyboard"
                        >
                          <Clapperboard className="w-3 h-3 text-purple-400" />
                          → Board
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
                          Hook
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
                          Task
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
                          Ask AI
                        </button>
                      </div>
                    </MagicCard>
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

      {/* DEEP TREND INTELLIGENCE DOSSIER SLIDE-OVER DRAWER */}
      <AnimatePresence>
        {selectedCluster && (
          <motion.div
            key="trend-dossier-backdrop"
            variants={backdropVariants}
            initial="initial"
            animate="animate"
            exit="exit"
            onClick={() => setSelectedClusterId(null)}
            className="fixed inset-0 z-50 flex justify-end"
            style={{ backgroundColor: "rgba(2, 6, 14, 0.7)", backdropFilter: "blur(6px)" }}
          >
            <motion.aside
              key={selectedCluster.id}
              initial={{ x: "100%", opacity: 0.8 }}
              animate={{ x: 0, opacity: 1 }}
              exit={{ x: "100%", opacity: 0.8 }}
              transition={springs.snappy}
              onClick={(e) => e.stopPropagation()}
              className="w-full max-w-2xl h-full border-l flex flex-col overflow-hidden shadow-2xl"
              style={{
                backgroundColor: "var(--bg-elevated)",
                borderColor: "rgba(34, 211, 238, 0.3)",
              }}
            >
              {/* Dossier Header */}
              <div
                className="px-5 py-4 border-b flex items-start justify-between gap-3 shrink-0"
                style={{ borderColor: "var(--border-subtle)", backgroundColor: "var(--bg-surface)" }}
              >
                <div className="space-y-1.5 min-w-0">
                  <div className="flex items-center gap-1.5 flex-wrap">
                    {(() => {
                      const st = stageStyle(selectedCluster.stage);
                      return (
                        <span
                          className="px-2 py-0.5 rounded-md border text-[9.5px] font-bold tracking-wider"
                          style={{ backgroundColor: st.bg, borderColor: st.border, color: st.text }}
                        >
                          {st.label}
                        </span>
                      );
                    })()}
                    <span className="px-2 py-0.5 rounded-md text-[9.5px] font-mono bg-emerald-500/15 text-emerald-300 border border-emerald-500/30">
                      ⚡ {selectedCluster.convergence_count} SOURCE{selectedCluster.convergence_count === 1 ? "" : "S"}
                    </span>
                    <span className="px-2 py-0.5 rounded-md text-[9.5px] font-mono uppercase bg-white/5" style={{ color: "var(--text-muted)" }}>
                      Window: {selectedCluster.predicted_lifespan || "week"}
                    </span>
                  </div>
                  <h2 className="text-[17px] font-bold leading-snug">{selectedCluster.topic}</h2>
                </div>
                <button
                  type="button"
                  onClick={() => setSelectedClusterId(null)}
                  className="p-1.5 rounded-xl hover:bg-white/10 opacity-75 hover:opacity-100 cursor-pointer shrink-0"
                >
                  <X className="w-4 h-4" />
                </button>
              </div>

              {/* Dossier Body */}
              <div className="flex-1 overflow-y-auto p-5 space-y-5">
                {/* 4 Telemetry Metrics */}
                <div className="grid grid-cols-2 sm:grid-cols-4 gap-2.5">
                  {[
                    { label: "Momentum", val: `${Math.round(selectedCluster.momentum_score)}/100`, color: "#22D3EE" },
                    (() => {
                      const vb = formatVelocityBadge(selectedCluster.velocity_delta_pct, selectedCluster.sparkline);
                      return { label: "Velocity Delta", val: vb.text, color: vb.color };
                    })(),
                    { label: "Opportunity", val: `${Math.round(selectedCluster.opportunity_score)}/100`, color: "#FBBF24" },
                    { label: "Cluster Signals", val: `${selectedCluster.signal_count}`, color: "#A78BFA" },
                  ].map((m) => (
                    <div
                      key={m.label}
                      className="p-3 rounded-xl border"
                      style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                    >
                      <div className="text-[10px] uppercase tracking-wider opacity-60">{m.label}</div>
                      <div className="text-lg font-bold font-mono mt-0.5" style={{ color: m.color }}>
                        {m.val}
                      </div>
                    </div>
                  ))}
                </div>

                {/* Executive AI Strategist Brief */}
                <div
                  className="p-4 rounded-2xl border space-y-3"
                  style={{
                    backgroundColor: "rgba(16, 185, 129, 0.06)",
                    borderColor: "rgba(16, 185, 129, 0.28)",
                  }}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-bold text-emerald-300 flex items-center gap-1.5">
                      <Sparkles className="w-3.5 h-3.5" />
                      Executive Trend Intelligence Brief
                    </span>
                    <div className="flex items-center gap-1.5">
                      <button
                        type="button"
                        onClick={() => handleDeepResearchTopic(selectedCluster.topic)}
                        className="px-2.5 py-1 rounded-lg border border-sky-400/40 bg-sky-500/15 text-[10.5px] font-semibold text-sky-200 hover:bg-sky-500/25 flex items-center gap-1 cursor-pointer"
                      >
                        <Globe className="w-3 h-3" />
                        Deep Research
                      </button>
                      <button
                        type="button"
                        disabled={synthesizingId === selectedCluster.id}
                        onClick={() => void handleSynthesize(selectedCluster.id)}
                        className="px-2.5 py-1 rounded-lg border border-emerald-500/35 text-[10.5px] font-semibold text-emerald-300 hover:bg-emerald-500/15 flex items-center gap-1 cursor-pointer disabled:opacity-50"
                      >
                        <RefreshCw className={`w-3 h-3 ${synthesizingId === selectedCluster.id ? "animate-spin" : ""}`} />
                        {synthesizingId === selectedCluster.id ? "Synthesizing..." : "Re-Synthesize AI"}
                      </button>
                    </div>
                  </div>

                  <p className="text-[12.5px] leading-relaxed">
                    {selectedCluster.ai_summary || selectedCluster.top_signal_title}
                  </p>

                  {selectedCluster.why_trending && (
                    <div className="p-3 rounded-xl border text-[11.5px] leading-relaxed" style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}>
                      <div className="text-[10px] font-bold uppercase tracking-wider text-cyan-300 mb-1">
                        Root Catalyst &amp; Inflection Signal
                      </div>
                      {selectedCluster.why_trending}
                    </div>
                  )}

                  {selectedCluster.recommended_action && (
                    <div className="p-3 rounded-xl border border-cyan-500/30 bg-cyan-500/10 text-[11.5px] flex items-start gap-2">
                      <Target className="w-4 h-4 text-cyan-300 shrink-0 mt-0.5" />
                      <div>
                        <div className="text-[10px] font-bold uppercase tracking-wider text-cyan-300 mb-0.5">
                          Recommended 24-Hour Move
                        </div>
                        <span className="text-cyan-50">{selectedCluster.recommended_action}</span>
                      </div>
                    </div>
                  )}
                </div>

                {/* Copyable Content Hooks & Viral Angles */}
                {selectedCluster.creative_angles.length > 0 && (
                  <div className="space-y-2">
                    <div className="text-[11px] font-bold uppercase tracking-wider text-emerald-300">
                      Ready-to-Use Content Hooks &amp; Builder Angles
                    </div>
                    <div className="space-y-2">
                      {selectedCluster.creative_angles.map((angle, idx) => (
                        <div
                          key={idx}
                          className="p-3 rounded-xl border flex items-start justify-between gap-3"
                          style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                        >
                          <div className="flex items-start gap-2 text-[12px] leading-relaxed">
                            <span className="font-mono font-bold text-emerald-400 shrink-0">{idx + 1}.</span>
                            <span>{angle}</span>
                          </div>
                          <div className="flex items-center gap-1 shrink-0">
                            <button
                              type="button"
                              onClick={() => {
                                void api.copyTextToClipboard(angle);
                                pushToast("Copied hook to clipboard", "success");
                              }}
                              className="p-1.5 rounded-lg border hover:bg-white/10 cursor-pointer"
                              style={{ borderColor: "var(--border-subtle)" }}
                              title="Copy hook"
                            >
                              <Copy className="w-3 h-3" />
                            </button>
                            <button
                              type="button"
                              onClick={() =>
                                void handoffToCaptionDraft({
                                  title: `${selectedCluster.topic} · Angle #${idx + 1}`,
                                  platform: "tiktok",
                                  hook: angle,
                                  caption: `${selectedCluster.ai_summary}\n\n${selectedCluster.why_trending}\n\nSource: ${selectedCluster.top_signal_url}`,
                                  hashtags: selectedCluster.keywords.slice(0, 5).map((k) => `#${k.replace(/[^a-zA-Z0-9]/g, "")}`),
                                })
                              }
                              className="px-2 py-1 rounded-lg border border-rose-500/30 bg-rose-500/10 text-rose-300 text-[10px] font-semibold hover:bg-rose-500/20 cursor-pointer"
                            >
                              Draft
                            </button>
                          </div>
                        </div>
                      ))}
                    </div>
                  </div>
                )}

                {/* Cross-Platform Convergence Breakdown */}
                {selectedSourceBreakdown.length > 0 && (
                  <div className="space-y-2">
                    <div className="text-[11px] font-bold uppercase tracking-wider opacity-75">
                      Cross-Source Convergence Matrix
                    </div>
                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                      {selectedSourceBreakdown.map((sb) => (
                        <div
                          key={sb.name}
                          className="p-2.5 rounded-xl border flex items-center justify-between gap-2"
                          style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                        >
                          <div className="min-w-0">
                            <div className="text-[12px] font-semibold truncate">{sb.name}</div>
                            <div className="text-[10px] font-mono opacity-65">
                              {sb.count} signal{sb.count === 1 ? "" : "s"} · peak eng {sb.topEng}
                            </div>
                          </div>
                          <span className="px-2 py-0.5 rounded-md font-mono text-[10.5px] font-bold bg-cyan-500/15 text-cyan-300 shrink-0">
                            Vel {sb.avgVel}
                          </span>
                        </div>
                      ))}
                    </div>
                  </div>
                )}

                {/* Underlying Cross-Source Live Signals */}
                <div className="space-y-2">
                  <div className="flex items-center justify-between">
                    <span className="text-[11px] font-bold uppercase tracking-wider opacity-75">
                      Underlying Live Signals ({selectedClusterSignals.length})
                    </span>
                    <button
                      type="button"
                      onClick={() => void openBrowserUrl(selectedCluster.top_signal_url, selectedCluster.topic)}
                      className="text-[11px] text-cyan-400 hover:underline flex items-center gap-1 cursor-pointer"
                    >
                      Open Lead Source <ArrowUpRight className="w-3 h-3" />
                    </button>
                  </div>

                  {selectedClusterSignals.length === 0 ? (
                    <div className="p-4 rounded-xl border text-xs opacity-65" style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}>
                      Lead source: {selectedCluster.top_signal_title}
                    </div>
                  ) : (
                    <div className="space-y-2">
                      {selectedClusterSignals.slice(0, 18).map((sig) => (
                        <div
                          key={sig.id}
                          className="p-3 rounded-xl border space-y-1.5 hover:border-cyan-500/40 transition-colors"
                          style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                        >
                          <div className="flex items-center justify-between gap-2 flex-wrap">
                            <div className="flex items-center gap-1.5 flex-wrap">
                              <span className="px-2 py-0.5 rounded-md text-[9.5px] font-semibold bg-cyan-500/15 text-cyan-300">
                                {sig.source_name}
                              </span>
                              <span className="text-[10px] font-mono text-emerald-400">
                                Vel {Math.round(sig.velocity_score)}
                              </span>
                              {sig.engagement_score > 0 && (
                                <span className="text-[10px] font-mono opacity-70">
                                  Eng {Math.round(sig.engagement_score)}
                                </span>
                              )}
                              {sig.author && (
                                <span className="text-[10px] opacity-60">by {sig.author}</span>
                              )}
                            </div>
                            <span className="text-[9.5px] font-mono opacity-55">
                              {sig.last_seen_at.slice(5, 16).replace("T", " ")}
                            </span>
                          </div>
                          <button
                            type="button"
                            onClick={() => void openBrowserUrl(sig.url, sig.title)}
                            className="text-[12.5px] font-semibold text-left hover:text-cyan-300 cursor-pointer flex items-center gap-1.5"
                          >
                            <span className="line-clamp-2">{sig.title}</span>
                            <ExternalLink className="w-3 h-3 text-cyan-400 shrink-0" />
                          </button>
                          {sig.summary && (
                            <p className="text-[11px] opacity-70 line-clamp-2 leading-relaxed">
                              {sig.summary}
                            </p>
                          )}
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>

              {/* Dossier Sticky Action Footer */}
              <div
                className="px-5 py-3 border-t flex items-center gap-2 flex-wrap shrink-0"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              >
                <button
                  type="button"
                  onClick={() => void handleAbsorbClusterIntoDarwin(selectedCluster)}
                  className="px-3 py-1.5 rounded-xl text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer bg-emerald-500/15 text-emerald-300 border border-emerald-500/35 hover:bg-emerald-500/25"
                >
                  <Brain className="w-3.5 h-3.5" />
                  Absorb → DARWIN
                </button>
                <button
                  type="button"
                  onClick={() =>
                    void handoffToStoryboard({
                      title: `Trend Brief · ${selectedCluster.topic}`,
                      cardType: "script",
                      body: `${selectedCluster.ai_summary || selectedCluster.top_signal_title}\n\nCatalyst: ${selectedCluster.why_trending}\n\nSource: ${selectedCluster.top_signal_url}`,
                      dataJson: {
                        hook: selectedCluster.creative_angles[0] || selectedCluster.top_signal_title,
                      },
                      openBoard: true,
                    })
                  }
                  className="px-3 py-1.5 rounded-xl border text-[11px] font-medium flex items-center gap-1.5 cursor-pointer hover:bg-white/5"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  <Clapperboard className="w-3.5 h-3.5 text-purple-400" />
                  Pin to Storyboard
                </button>
                <button
                  type="button"
                  onClick={() =>
                    void handoffToTask({
                      title: `Execute trend: ${selectedCluster.topic}`,
                      notesMd: `${selectedCluster.ai_summary}\n\nRecommended Action: ${selectedCluster.recommended_action}\n\nSource: ${selectedCluster.top_signal_url}`,
                      horizon: "today",
                    })
                  }
                  className="px-3 py-1.5 rounded-xl border text-[11px] font-medium flex items-center gap-1.5 cursor-pointer hover:bg-white/5"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  <ListTodo className="w-3.5 h-3.5 text-amber-400" />
                  + Today Task
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setSelectedClusterId(null);
                    launchAiPrompt(
                      `Deep-dive this breakout trend from Pulse Trends Radar and build me an execution plan + 5-scene storyboard script:\nTopic: ${selectedCluster.topic} (${selectedCluster.stage}, ${selectedCluster.momentum_score}/100 across ${selectedCluster.sources.join(", ")})\nSummary: ${selectedCluster.ai_summary || selectedCluster.top_signal_title}\nCatalyst: ${selectedCluster.why_trending}\nSource: ${selectedCluster.top_signal_url}`
                    );
                  }}
                  className="holo-cta px-3.5 py-1.5 rounded-xl text-[11px] font-bold flex items-center gap-1.5 cursor-pointer ml-auto"
                >
                  <Bot className="w-3.5 h-3.5" />
                  Ask DARWIN Deep-Dive
                </button>
              </div>
            </motion.aside>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
};
