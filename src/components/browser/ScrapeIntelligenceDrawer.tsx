import React, { useMemo, useState } from "react";
import {
  BookmarkPlus,
  Bot,
  Camera,
  Check,
  Clapperboard,
  Clock,
  Copy,
  Database,
  ExternalLink,
  FilePenLine,
  FileText,
  Hash,
  Image as ImageIcon,
  Link2,
  ListTodo,
  Radar,
  RefreshCw,
  Sparkles,
  Table as TableIcon,
  Trash2,
  TrendingUp,
  Workflow,
  X,
} from "lucide-react";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type { BrowserTab, ScrapeSnapshot } from "../../types";

interface ParsedPayload {
  source?: string;
  url?: string;
  domain?: string;
  title?: string;
  description?: string;
  word_count?: number;
  reading_mins?: number;
  headings?: Array<{ level?: string; text?: string }>;
  top_keywords?: Array<{ word: string; count: number }>;
  metrics?: string[];
  hashtags?: string[];
  handles?: string[];
  items?: Array<{
    title?: string;
    url?: string;
    metric?: string;
    snippet?: string;
    image?: string;
  }>;
  tables?: Array<{
    name?: string;
    headers?: string[];
    rows?: string[][];
  }>;
  links?: Array<{ text?: string; url?: string; external?: boolean }>;
  images?: Array<{ url?: string; alt?: string; width?: number; height?: number }>;
  excerpt?: string;
}

interface ParsedDiff {
  has_previous?: boolean;
  previous_snapshot_id?: string;
  summary?: string;
  word_delta?: number;
  items_delta?: number;
  new_items?: Array<{ title?: string; url?: string; metric?: string }>;
  rising_keywords?: Array<{ word: string; delta: number; count: number }>;
}

interface ScrapeIntelligenceDrawerProps {
  activeTab: BrowserTab | null;
  onClose: () => void;
  onOpenUrl: (url: string) => void;
}

function safeJsonParse<T>(raw: string | undefined | null, fallback: T): T {
  if (!raw) return fallback;
  try {
    return JSON.parse(raw) as T;
  } catch {
    return fallback;
  }
}

function escapeCsvCell(val: unknown): string {
  const s = String(val ?? "").replace(/\r?\n/g, " ");
  if (s.includes(",") || s.includes('"')) {
    return `"${s.replace(/"/g, '""')}"`;
  }
  return s;
}

export const ScrapeIntelligenceDrawer: React.FC<ScrapeIntelligenceDrawerProps> = ({
  activeTab,
  onClose,
  onOpenUrl,
}) => {
  const {
    scrapeSnapshots,
    scrapeRecipes,
    activeScrapeSnapshotId,
    setActiveScrapeSnapshotId,
    refreshBrowser,
    refreshAutomations,
    setSelectedAutomationId,
    setSection,
    launchAiPrompt,
    handoffToCaptionDraft,
    handoffToStoryboard,
    handoffToTask,
    publishFlowThread,
    pushToast,
  } = usePulse();

  const [subTab, setSubTab] = useState<"trends" | "data" | "media" | "flows">("trends");
  const [selector, setSelector] = useState("");
  const [recipeName, setRecipeName] = useState("");
  const [scraping, setScraping] = useState(false);
  const [savingRecipe, setSavingRecipe] = useState(false);
  const [onlyExternalLinks, setOnlyExternalLinks] = useState(false);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [creatingMonitor, setCreatingMonitor] = useState(false);

  const selectedSnapshot: ScrapeSnapshot | null = useMemo(() => {
    if (activeScrapeSnapshotId) {
      const hit = scrapeSnapshots.find((s) => s.id === activeScrapeSnapshotId);
      if (hit) return hit;
    }
    if (activeTab && activeTab.url !== "pulse://newtab") {
      const match = scrapeSnapshots.find((s) => s.url === activeTab.url);
      if (match) return match;
    }
    return scrapeSnapshots[0] ?? null;
  }, [activeScrapeSnapshotId, activeTab, scrapeSnapshots]);

  const payload = useMemo<ParsedPayload>(
    () => safeJsonParse<ParsedPayload>(selectedSnapshot?.payload_json, {}),
    [selectedSnapshot?.payload_json]
  );

  const diff = useMemo<ParsedDiff>(
    () => safeJsonParse<ParsedDiff>(selectedSnapshot?.diff_json, {}),
    [selectedSnapshot?.diff_json]
  );

  const copyText = (text: string, key: string, label: string) => {
    void api.copyTextToClipboard(text).catch(() => navigator.clipboard?.writeText(text));
    setCopiedKey(key);
    pushToast(`Copied ${label}`, "success");
    window.setTimeout(() => setCopiedKey((cur) => (cur === key ? null : cur)), 1600);
  };

  const handleRunScrape = async () => {
    if (!activeTab || activeTab.url === "pulse://newtab") {
      pushToast("Open a website first before scraping.", "warning");
      return;
    }
    setScraping(true);
    try {
      const snap = await api.browserScrapePage({
        tabId: activeTab.id,
        url: activeTab.url,
        selector: selector.trim() || null,
        recipeName: recipeName.trim() || null,
      });
      setActiveScrapeSnapshotId(snap.id);
      await refreshBrowser();
      pushToast(
        `Scraped ${snap.items_count} items & ${snap.tables_count} tables from ${snap.domain}`,
        "success"
      );
    } catch (err) {
      pushToast(`Scrape failed: ${String(err)}`, "error");
    } finally {
      setScraping(false);
    }
  };

  const handleSaveRecipe = async () => {
    const sel = selector.trim();
    const name = recipeName.trim() || (activeTab ? `${activeTab.title.slice(0, 28)} Selector` : "Custom Recipe");
    if (!sel) {
      pushToast("Enter a CSS selector first (e.g. article, .card, h2)", "warning");
      return;
    }
    setSavingRecipe(true);
    try {
      let domainPattern = "*";
      if (activeTab?.url && activeTab.url.startsWith("http")) {
        try {
          domainPattern = new URL(activeTab.url).hostname;
        } catch {
          domainPattern = "*";
        }
      }
      await api.browserUpsertScrapeRecipe({
        name,
        domain_pattern: domainPattern,
        selector: sel,
        extract_mode: "auto",
        notes: `Saved from ${activeTab?.url ?? "Pulse Browser"}`,
      });
      await refreshBrowser();
      pushToast(`Saved scrape recipe "${name}"`, "success");
    } catch (err) {
      pushToast(`Could not save recipe: ${String(err)}`, "error");
    } finally {
      setSavingRecipe(false);
    }
  };

  const handleAnalyzeInAi = () => {
    if (!selectedSnapshot) return;
    const kwList = (payload.top_keywords ?? [])
      .slice(0, 12)
      .map((k) => `${k.word} (${k.count})`)
      .join(", ");
    const metrics = (payload.metrics ?? []).slice(0, 12).join(", ");
    const tags = (payload.hashtags ?? []).slice(0, 12).join(" ");
    const itemsPreview = (payload.items ?? [])
      .slice(0, 12)
      .map((it, idx) => `${idx + 1}. ${it.title || it.snippet || "Item"}${it.metric ? ` [${it.metric}]` : ""}`)
      .join("\n");
    const diffLine = diff.has_previous && diff.summary ? `\nTrend Diff vs Prior Snapshot: ${diff.summary}` : "";
    const prompt = [
      `Analyze this live web trend scrape from Pulse Browser and give me actionable insights, viral content angles, and concrete next steps:`,
      `Source: ${selectedSnapshot.title} (${selectedSnapshot.url})`,
      `Stats: ${selectedSnapshot.word_count} words, ${selectedSnapshot.items_count} extracted items, ${selectedSnapshot.tables_count} tables`,
      kwList ? `Top Trending Keywords: ${kwList}` : "",
      metrics ? `Detected Metrics/Prices: ${metrics}` : "",
      tags ? `Hashtags: ${tags}` : "",
      diffLine,
      itemsPreview ? `\nTop Extracted Items:\n${itemsPreview}` : "",
      `\nDeliver: 1) Top 3 emerging trends & why they matter, 2) 3 high-retention content hooks tailored for TikTok/Reels/X, 3) Recommended tasks I should add to Today.`,
    ]
      .filter(Boolean)
      .join("\n");
    launchAiPrompt(prompt);
  };

  const handleSaveToScratchpad = async () => {
    if (!selectedSnapshot) return;
    try {
      const kws = (payload.top_keywords ?? []).slice(0, 12).map((k) => `- **${k.word}** (${k.count})`).join("\n");
      const itemsMd = (payload.items ?? [])
        .slice(0, 15)
        .map((it, i) => `${i + 1}. [${it.title || "Item"}](${it.url || selectedSnapshot.url})${it.metric ? ` — \`${it.metric}\`` : ""}`)
        .join("\n");
      const body = [
        `# Trend Brief · ${selectedSnapshot.title}`,
        `> Source: ${selectedSnapshot.url} · Scraped ${selectedSnapshot.created_at.slice(0, 16).replace("T", " ")}`,
        diff.has_previous && diff.summary ? `\n**Trend Delta:** ${diff.summary}` : "",
        kws ? `\n## Top Keywords\n${kws}` : "",
        (payload.metrics ?? []).length > 0 ? `\n## Metrics & Prices\n${(payload.metrics ?? []).slice(0, 16).join(" · ")}` : "",
        itemsMd ? `\n## Extracted Items (${selectedSnapshot.items_count})\n${itemsMd}` : "",
      ]
        .filter(Boolean)
        .join("\n");
      await api.createNote({
        title: `Trend Brief · ${selectedSnapshot.domain}`,
        content_md: body,
      });
      publishFlowThread({
        label: `Saved trend brief for ${selectedSnapshot.domain}`,
        actionLabel: "Open Scratchpad",
        accent: "#06B6D4",
        run: () => setSection("notes"),
      });
      pushToast(`Saved Trend Brief to Scratchpad (indexed in Pulse Brain)`, "success");
    } catch (err) {
      pushToast(`Failed to save brief: ${String(err)}`, "error");
    }
  };

  const handleDraftCaption = () => {
    if (!selectedSnapshot) return;
    const topKws = (payload.top_keywords ?? []).slice(0, 5).map((k) => k.word);
    const hashtags = (payload.hashtags ?? []).slice(0, 6);
    const topItems = (payload.items ?? []).slice(0, 3).map((i) => `• ${i.title || i.snippet}`).join("\n");
    void handoffToCaptionDraft({
      title: `Trend Take · ${selectedSnapshot.domain}`,
      platform: "tiktok",
      hook: `Everyone is talking about ${topKws[0] || selectedSnapshot.domain} right now — here's the real signal:`,
      caption: `${topItems || payload.description || selectedSnapshot.title}\n\nSource: ${selectedSnapshot.url}`,
      hashtags:
        hashtags.length > 0
          ? hashtags
          : topKws.map((w) => `#${w.replace(/[^a-zA-Z0-9]/g, "")}`),
    });
  };

  const handleCreateTask = () => {
    if (!selectedSnapshot) return;
    const topKw = (payload.top_keywords ?? []).slice(0, 4).map((k) => k.word).join(", ");
    void handoffToTask({
      title: `Act on ${selectedSnapshot.domain} trend: ${selectedSnapshot.title.slice(0, 64)}`,
      notesMd: `Scraped from ${selectedSnapshot.url}\n\nTop keywords: ${topKw || "n/a"}\nItems captured: ${selectedSnapshot.items_count}\n${diff.summary ? `Trend delta: ${diff.summary}` : ""}`,
      horizon: "today",
    });
  };

  const handleScheduleMonitorAutomation = async () => {
    const targetUrl = selectedSnapshot?.url || activeTab?.url;
    if (!targetUrl || targetUrl === "pulse://newtab") {
      pushToast("Navigate to a website first to schedule a Trend Monitor.", "warning");
      return;
    }
    setCreatingMonitor(true);
    try {
      const host = selectedSnapshot?.domain || (() => {
        try {
          return new URL(targetUrl).hostname;
        } catch {
          return "website";
        }
      })();
      const created = await api.upsertAutomation({
        name: `Trend Monitor · ${host}`,
        description: `Automatically scrapes ${host} on schedule, detects new trending items vs previous snapshot, and summarizes changes with AI.`,
        icon: "radar",
        color: "#06B6D4",
        enabled: true,
        strict_local: false,
        builder_mode: "linear",
        trigger: { type: "schedule", interval_mins: 360 },
        nodes: [
          {
            id: "step_1",
            label: `Scrape ${host}`,
            node_type: "scrape_url",
            x: 80,
            y: 120,
            config: {
              url: targetUrl,
              selector: selector.trim(),
              recipe_name: recipeName.trim() || `Monitor ${host}`,
            },
          },
          {
            id: "step_2",
            label: "Summarize Trend Shifts",
            node_type: "local_ai_prompt",
            x: 420,
            y: 120,
            config: {
              prompt:
                "Summarize the top trending signals and newly detected changes from this scrape:\nTitle: {{steps.step_1.title}}\nItems: {{steps.step_1.items_count}}\nDiff: {{steps.step_1.diff_summary}}\nTop Keywords: {{steps.step_1.top_keywords}}",
              thinking: false,
            },
          },
          {
            id: "step_3",
            label: "Notify Trend Alert",
            node_type: "notify",
            x: 760,
            y: 120,
            config: {
              title: `Trend Update · ${host}`,
              body: "{{steps.step_1.diff_summary}}",
            },
          },
        ],
        edges: [
          { id: "e1", from: "step_1", to: "step_2" },
          { id: "e2", from: "step_2", to: "step_3" },
        ],
      });
      await refreshAutomations();
      setSelectedAutomationId(created.id);
      publishFlowThread({
        label: `Scheduled 6h Trend Monitor for ${host}`,
        actionLabel: "Open Automation",
        accent: "#06B6D4",
        run: () => {
          setSelectedAutomationId(created.id);
          setSection("automations");
        },
      });
      pushToast(`Created Trend Monitor automation for ${host}!`, "success");
    } catch (err) {
      pushToast(`Could not create automation: ${String(err)}`, "error");
    } finally {
      setCreatingMonitor(false);
    }
  };

  const maxKwCount = Math.max(1, ...(payload.top_keywords ?? []).map((k) => k.count));
  const filteredLinks = useMemo(() => {
    const all = payload.links ?? [];
    return onlyExternalLinks ? all.filter((l) => l.external) : all;
  }, [onlyExternalLinks, payload.links]);

  const exportItemsCsv = () => {
    const items = payload.items ?? [];
    const header = "Title,Metric,URL,Snippet";
    const rows = items.map((i) =>
      [i.title, i.metric, i.url, i.snippet].map(escapeCsvCell).join(",")
    );
    copyText([header, ...rows].join("\n"), "items-csv", `${items.length} items as CSV`);
  };

  return (
    <aside
      className="w-[430px] shrink-0 h-full border-l flex flex-col overflow-hidden"
      style={{
        backgroundColor: "var(--bg-surface)",
        borderColor: "var(--border-subtle)",
      }}
    >
      {/* Header */}
      <div
        className="px-3.5 py-2.5 border-b flex items-center justify-between gap-2"
        style={{ borderColor: "var(--border-subtle)" }}
      >
        <div className="flex items-center gap-2 min-w-0">
          <div className="w-7 h-7 rounded-lg flex items-center justify-center bg-cyan-500/15 text-cyan-400 shrink-0">
            <Radar className="w-4 h-4" />
          </div>
          <div className="min-w-0">
            <div className="text-[12.5px] font-semibold truncate">Trend & Data Scraper</div>
            <div className="text-[10px] truncate" style={{ color: "var(--text-muted)" }}>
              Live WebView2 DOM + Rust Trend Diff Engine
            </div>
          </div>
        </div>
        <div className="flex items-center gap-1.5 shrink-0">
          <button
            type="button"
            disabled={scraping || !activeTab || activeTab.url === "pulse://newtab"}
            onClick={() => void handleRunScrape()}
            className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg text-[11px] font-semibold cursor-pointer transition-all disabled:opacity-40"
            style={{
              backgroundColor: "rgba(6, 182, 212, 0.18)",
              color: "#22D3EE",
              border: "1px solid rgba(6, 182, 212, 0.42)",
            }}
          >
            <RefreshCw className={`w-3.5 h-3.5 ${scraping ? "animate-spin" : ""}`} />
            {scraping ? "Scraping..." : "Scrape Page"}
          </button>
          <button
            type="button"
            onClick={onClose}
            className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
            style={{ color: "var(--text-muted)" }}
            title="Close Scraper Drawer"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      {/* Selector & Recipe Bar */}
      <div
        className="px-3.5 py-2 border-b space-y-1.5"
        style={{ borderColor: "var(--border-subtle)", backgroundColor: "var(--bg-canvas)" }}
      >
        <div className="flex items-center gap-1.5">
          <input
            value={selector}
            onChange={(e) => setSelector(e.target.value)}
            placeholder="Optional CSS selector (e.g. article, .card, tr)"
            className="flex-1 min-w-0 h-7 px-2.5 rounded-lg border text-[11px] font-mono outline-none"
            style={{
              backgroundColor: "var(--bg-surface)",
              borderColor: "var(--border-subtle)",
              color: "var(--text-primary)",
            }}
          />
          <button
            type="button"
            disabled={savingRecipe || !selector.trim()}
            onClick={() => void handleSaveRecipe()}
            className="h-7 px-2 rounded-lg border text-[10.5px] font-medium flex items-center gap-1 cursor-pointer hover:bg-white/5 disabled:opacity-40 shrink-0"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
            title="Save CSS selector as reusable Scrape Recipe"
          >
            <BookmarkPlus className="w-3 h-3" />
            Save
          </button>
        </div>
        {scrapeRecipes.length > 0 && (
          <div className="flex items-center gap-1 overflow-x-auto pb-0.5">
            <span className="text-[9.5px] uppercase tracking-wider shrink-0" style={{ color: "var(--text-muted)" }}>
              Recipes:
            </span>
            {scrapeRecipes.slice(0, 6).map((r) => (
              <button
                key={r.id}
                type="button"
                onClick={() => {
                  setSelector(r.selector);
                  setRecipeName(r.name);
                }}
                className="px-2 py-0.5 rounded-md border text-[10px] shrink-0 cursor-pointer hover:border-cyan-500/40"
                style={{
                  backgroundColor: selector === r.selector ? "rgba(6,182,212,0.14)" : "var(--bg-surface)",
                  borderColor: selector === r.selector ? "rgba(6,182,212,0.4)" : "var(--border-subtle)",
                  color: selector === r.selector ? "#22D3EE" : "var(--text-secondary)",
                }}
                title={`${r.selector} (${r.domain_pattern})`}
              >
                {r.name}
              </button>
            ))}
          </div>
        )}
      </div>

      {/* Sub-Tabs */}
      <div
        className="px-3 pt-2 pb-1.5 border-b flex items-center gap-1"
        style={{ borderColor: "var(--border-subtle)" }}
      >
        {(
          [
            { id: "trends", label: "Trends", icon: <TrendingUp className="w-3 h-3" /> },
            {
              id: "data",
              label: `Data (${(payload.items?.length ?? 0) + (payload.tables?.length ?? 0)})`,
              icon: <Database className="w-3 h-3" />,
            },
            {
              id: "media",
              label: `Media (${payload.images?.length ?? 0})`,
              icon: <ImageIcon className="w-3 h-3" />,
            },
            {
              id: "flows",
              label: `Flows (${scrapeSnapshots.length})`,
              icon: <Workflow className="w-3 h-3" />,
            },
          ] as const
        ).map((t) => {
          const active = subTab === t.id;
          return (
            <button
              key={t.id}
              type="button"
              onClick={() => setSubTab(t.id)}
              className="flex-1 flex items-center justify-center gap-1 py-1.5 px-2 rounded-lg text-[11px] font-medium cursor-pointer transition-colors"
              style={{
                backgroundColor: active ? "rgba(6,182,212,0.16)" : "transparent",
                color: active ? "#22D3EE" : "var(--text-secondary)",
              }}
            >
              {t.icon}
              <span className="truncate">{t.label}</span>
            </button>
          );
        })}
      </div>

      {/* Content */}
      <div className="flex-1 overflow-y-auto p-3.5 space-y-3">
        {!selectedSnapshot ? (
          <div className="py-10 text-center space-y-3">
            <div className="w-11 h-11 rounded-2xl mx-auto flex items-center justify-center bg-cyan-500/12 text-cyan-400">
              <Radar className="w-5 h-5" />
            </div>
            <div className="space-y-1">
              <div className="text-[13px] font-semibold">No Scrape Snapshots Yet</div>
              <p className="text-[11.5px] leading-relaxed px-4" style={{ color: "var(--text-muted)" }}>
                Browse any website — Hacker News, TikTok Creative Center, Reddit, Product Hunt, or competitor pages — and click{" "}
                <span className="text-cyan-400 font-medium">Scrape Page</span> to extract structured trends, tables, metrics, and historical diffs.
              </p>
            </div>
          </div>
        ) : (
          <>
            {/* Active Snapshot Banner */}
            <div
              className="p-2.5 rounded-xl border space-y-1.5"
              style={{
                backgroundColor: "var(--bg-canvas)",
                borderColor: "var(--border-subtle)",
              }}
            >
              <div className="flex items-start justify-between gap-2">
                <div className="min-w-0">
                  <div className="text-[12px] font-semibold truncate" title={selectedSnapshot.title}>
                    {selectedSnapshot.title}
                  </div>
                  <button
                    type="button"
                    onClick={() => onOpenUrl(selectedSnapshot.url)}
                    className="text-[10.5px] font-mono text-cyan-400 hover:underline flex items-center gap-1 truncate max-w-full cursor-pointer"
                  >
                    <ExternalLink className="w-2.5 h-2.5 shrink-0" />
                    <span className="truncate">{selectedSnapshot.domain}</span>
                  </button>
                </div>
                <span className="text-[9.5px] font-mono px-1.5 py-0.5 rounded bg-white/5 shrink-0" style={{ color: "var(--text-muted)" }}>
                  {selectedSnapshot.created_at.slice(5, 16).replace("T", " ")}
                </span>
              </div>

              {/* Trend Diff Callout */}
              {diff.has_previous && diff.summary && (
                <div
                  className="px-2.5 py-1.5 rounded-lg text-[10.5px] flex items-start gap-1.5"
                  style={{
                    backgroundColor: "rgba(16, 185, 129, 0.12)",
                    border: "1px solid rgba(16, 185, 129, 0.3)",
                    color: "#34D399",
                  }}
                >
                  <TrendingUp className="w-3.5 h-3.5 shrink-0 mt-0.5" />
                  <div className="min-w-0">
                    <div className="font-semibold">Trend Diff vs Prior Snapshot</div>
                    <div className="opacity-90">{diff.summary}</div>
                    {(diff.rising_keywords ?? []).length > 0 && (
                      <div className="flex flex-wrap gap-1 mt-1">
                        {(diff.rising_keywords ?? []).slice(0, 6).map((rk) => (
                          <span key={rk.word} className="px-1.5 py-0.5 rounded bg-emerald-500/20 font-mono text-[9.5px]">
                            +{rk.delta} {rk.word}
                          </span>
                        ))}
                      </div>
                    )}
                  </div>
                </div>
              )}

              {/* Quick Handoff Action Row */}
              <div className="grid grid-cols-2 gap-1.5 pt-1">
                <button
                  type="button"
                  onClick={handleAnalyzeInAi}
                  className="flex items-center justify-center gap-1.5 py-1.5 px-2 rounded-lg text-[10.5px] font-semibold cursor-pointer transition-colors"
                  style={{
                    backgroundColor: "rgba(16,185,129,0.14)",
                    color: "#34D399",
                    border: "1px solid rgba(16,185,129,0.32)",
                  }}
                >
                  <Bot className="w-3 h-3" />
                  Analyze in AI Studio
                </button>
                <button
                  type="button"
                  onClick={() => void handleSaveToScratchpad()}
                  className="flex items-center justify-center gap-1.5 py-1.5 px-2 rounded-lg text-[10.5px] font-medium cursor-pointer hover:bg-white/5 border"
                  style={{ borderColor: "var(--border-subtle)", color: "var(--text-primary)" }}
                >
                  <FileText className="w-3 h-3 text-indigo-400" />
                  Save Brief → Notes
                </button>
              </div>
            </div>

            {subTab === "trends" && (
              <div className="space-y-3">
                {/* Key Stats Grid */}
                <div className="grid grid-cols-3 gap-1.5">
                  {[
                    { label: "Words", val: selectedSnapshot.word_count.toLocaleString() },
                    { label: "Items", val: selectedSnapshot.items_count },
                    { label: "Tables", val: selectedSnapshot.tables_count },
                    { label: "Links", val: selectedSnapshot.links_count },
                    { label: "Images", val: selectedSnapshot.images_count },
                    { label: "Read", val: `${payload.reading_mins ?? 1}m` },
                  ].map((stat) => (
                    <div
                      key={stat.label}
                      className="px-2.5 py-2 rounded-xl border text-center"
                      style={{
                        backgroundColor: "var(--bg-canvas)",
                        borderColor: "var(--border-subtle)",
                      }}
                    >
                      <div className="text-[13px] font-bold font-mono">{stat.val}</div>
                      <div className="text-[9.5px] uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
                        {stat.label}
                      </div>
                    </div>
                  ))}
                </div>

                {/* Top Trending Keywords Bar Chart */}
                {(payload.top_keywords ?? []).length > 0 && (
                  <div
                    className="p-3 rounded-xl border space-y-2"
                    style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                  >
                    <div className="flex items-center justify-between">
                      <span className="text-[11px] font-semibold flex items-center gap-1.5">
                        <Sparkles className="w-3.5 h-3.5 text-cyan-400" />
                        Top Keyword Signals
                      </span>
                      <button
                        type="button"
                        onClick={() =>
                          copyText(
                            (payload.top_keywords ?? []).map((k) => `${k.word} (${k.count})`).join(", "),
                            "keywords",
                            "top keywords"
                          )
                        }
                        className="text-[10px] hover:underline cursor-pointer"
                        style={{ color: "var(--text-muted)" }}
                      >
                        {copiedKey === "keywords" ? "Copied!" : "Copy"}
                      </button>
                    </div>
                    <div className="space-y-1.5">
                      {(payload.top_keywords ?? []).slice(0, 10).map((kw) => {
                        const pct = Math.max(8, Math.round((kw.count / maxKwCount) * 100));
                        return (
                          <div key={kw.word} className="space-y-0.5">
                            <div className="flex items-center justify-between text-[11px]">
                              <span className="font-medium truncate">{kw.word}</span>
                              <span className="font-mono text-[10px]" style={{ color: "var(--text-muted)" }}>
                                {kw.count}×
                              </span>
                            </div>
                            <div className="h-1.5 rounded-full overflow-hidden bg-white/5">
                              <div
                                className="h-full rounded-full"
                                style={{
                                  width: `${pct}%`,
                                  background: "linear-gradient(90deg, #06B6D4, #10B981)",
                                }}
                              />
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                )}

                {/* Detected Metrics & Prices */}
                {(payload.metrics ?? []).length > 0 && (
                  <div
                    className="p-3 rounded-xl border space-y-2"
                    style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                  >
                    <div className="text-[11px] font-semibold">Detected Metrics & Prices</div>
                    <div className="flex flex-wrap gap-1.5">
                      {(payload.metrics ?? []).slice(0, 20).map((m, i) => (
                        <button
                          key={`${m}-${i}`}
                          type="button"
                          onClick={() => copyText(m, `m-${i}`, m)}
                          className="px-2 py-0.5 rounded-lg border text-[10.5px] font-mono cursor-pointer hover:border-amber-400/50"
                          style={{
                            backgroundColor: "rgba(245, 158, 11, 0.1)",
                            borderColor: "rgba(245, 158, 11, 0.28)",
                            color: "#FBBF24",
                          }}
                        >
                          {m}
                        </button>
                      ))}
                    </div>
                  </div>
                )}

                {/* Hashtags & Handles */}
                {((payload.hashtags ?? []).length > 0 || (payload.handles ?? []).length > 0) && (
                  <div
                    className="p-3 rounded-xl border space-y-2"
                    style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                  >
                    <div className="text-[11px] font-semibold flex items-center gap-1.5">
                      <Hash className="w-3.5 h-3.5 text-rose-400" />
                      Hashtags & Handles
                    </div>
                    <div className="flex flex-wrap gap-1.5">
                      {(payload.hashtags ?? []).slice(0, 16).map((h) => (
                        <button
                          key={h}
                          type="button"
                          onClick={() => copyText(h, h, h)}
                          className="px-2 py-0.5 rounded-lg text-[10.5px] font-mono cursor-pointer bg-rose-500/12 text-rose-300 border border-rose-500/25"
                        >
                          {h}
                        </button>
                      ))}
                      {(payload.handles ?? []).slice(0, 12).map((h) => (
                        <button
                          key={h}
                          type="button"
                          onClick={() => copyText(h, h, h)}
                          className="px-2 py-0.5 rounded-lg text-[10.5px] font-mono cursor-pointer bg-indigo-500/12 text-indigo-300 border border-indigo-500/25"
                        >
                          {h}
                        </button>
                      ))}
                    </div>
                  </div>
                )}

                {/* Page Description */}
                {payload.description && (
                  <div
                    className="p-3 rounded-xl border space-y-1"
                    style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                  >
                    <div className="text-[10.5px] font-semibold uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
                      Meta Summary
                    </div>
                    <p className="text-[11.5px] leading-relaxed" style={{ color: "var(--text-secondary)" }}>
                      {payload.description}
                    </p>
                  </div>
                )}
              </div>
            )}

            {subTab === "data" && (
              <div className="space-y-3">
                {/* Export Bar */}
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[11px] font-semibold">
                    Extracted Feed / Cards ({payload.items?.length ?? 0})
                  </span>
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      onClick={exportItemsCsv}
                      className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[10.5px] cursor-pointer hover:bg-white/5"
                      style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                    >
                      {copiedKey === "items-csv" ? <Check className="w-3 h-3 text-emerald-400" /> : <Copy className="w-3 h-3" />}
                      CSV
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        copyText(
                          JSON.stringify(payload.items ?? [], null, 2),
                          "items-json",
                          "extracted JSON"
                        )
                      }
                      className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[10.5px] cursor-pointer hover:bg-white/5"
                      style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                    >
                      {copiedKey === "items-json" ? <Check className="w-3 h-3 text-emerald-400" /> : <Copy className="w-3 h-3" />}
                      JSON
                    </button>
                  </div>
                </div>

                {/* Extracted Items List */}
                {(payload.items ?? []).length === 0 ? (
                  <div className="p-4 rounded-xl border text-center text-[11px]" style={{ borderColor: "var(--border-subtle)", color: "var(--text-muted)" }}>
                    No repeated cards auto-detected. Try specifying a custom CSS selector above (e.g. <code className="font-mono">article</code> or <code className="font-mono">.item</code>).
                  </div>
                ) : (
                  <div className="space-y-1.5">
                    {(payload.items ?? []).slice(0, 40).map((it, idx) => (
                      <div
                        key={idx}
                        className="p-2.5 rounded-xl border space-y-1"
                        style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                      >
                        <div className="flex items-start justify-between gap-2">
                          <div className="text-[11.5px] font-medium leading-snug">
                            {it.title || it.snippet || `Item #${idx + 1}`}
                          </div>
                          {it.metric && (
                            <span className="px-1.5 py-0.5 rounded bg-amber-500/15 text-amber-300 font-mono text-[9.5px] shrink-0">
                              {it.metric}
                            </span>
                          )}
                        </div>
                        {it.url && (
                          <button
                            type="button"
                            onClick={() => onOpenUrl(it.url!)}
                            className="text-[10px] font-mono text-cyan-400 hover:underline truncate block max-w-full cursor-pointer text-left"
                          >
                            {it.url}
                          </button>
                        )}
                      </div>
                    ))}
                  </div>
                )}

                {/* HTML Tables */}
                {(payload.tables ?? []).length > 0 && (
                  <div className="space-y-2.5 pt-2">
                    <div className="text-[11px] font-semibold flex items-center gap-1.5">
                      <TableIcon className="w-3.5 h-3.5 text-cyan-400" />
                      HTML Tables ({payload.tables?.length ?? 0})
                    </div>
                    {(payload.tables ?? []).map((tbl, tIdx) => {
                      const headers = tbl.headers ?? [];
                      const rows = tbl.rows ?? [];
                      return (
                        <div
                          key={tIdx}
                          className="rounded-xl border overflow-hidden"
                          style={{ borderColor: "var(--border-subtle)", backgroundColor: "var(--bg-canvas)" }}
                        >
                          <div
                            className="px-2.5 py-1.5 border-b flex items-center justify-between text-[10.5px]"
                            style={{ borderColor: "var(--border-subtle)" }}
                          >
                            <span className="font-semibold">
                              {tbl.name || `Table ${tIdx + 1}`} ({rows.length} rows)
                            </span>
                            <button
                              type="button"
                              onClick={() => {
                                const csv = [
                                  headers.map(escapeCsvCell).join(","),
                                  ...rows.map((r) => r.map(escapeCsvCell).join(",")),
                                ].join("\n");
                                copyText(csv, `tbl-${tIdx}`, `Table ${tIdx + 1} CSV`);
                              }}
                              className="text-cyan-400 hover:underline cursor-pointer"
                            >
                              {copiedKey === `tbl-${tIdx}` ? "Copied CSV!" : "Copy CSV"}
                            </button>
                          </div>
                          <div className="overflow-x-auto max-h-52">
                            <table className="w-full text-[10.5px] border-collapse">
                              {headers.length > 0 && (
                                <thead>
                                  <tr className="border-b" style={{ borderColor: "var(--border-subtle)" }}>
                                    {headers.slice(0, 6).map((h, hi) => (
                                      <th key={hi} className="text-left px-2 py-1 font-semibold opacity-80 whitespace-nowrap">
                                        {h}
                                      </th>
                                    ))}
                                  </tr>
                                </thead>
                              )}
                              <tbody>
                                {rows.slice(0, 15).map((row, ri) => (
                                  <tr key={ri} className="border-b last:border-b-0" style={{ borderColor: "var(--border-subtle)" }}>
                                    {row.slice(0, 6).map((cell, ci) => (
                                      <td key={ci} className="px-2 py-1 opacity-85 max-w-[140px] truncate">
                                        {cell}
                                      </td>
                                    ))}
                                  </tr>
                                ))}
                              </tbody>
                            </table>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            )}

            {subTab === "media" && (
              <div className="space-y-3">
                {/* Scraped Images */}
                <div className="space-y-2">
                  <div className="text-[11px] font-semibold">
                    Images ({payload.images?.length ?? 0})
                  </div>
                  {(payload.images ?? []).length === 0 ? (
                    <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                      No images extracted on this snapshot.
                    </div>
                  ) : (
                    <div className="grid grid-cols-2 gap-2">
                      {(payload.images ?? []).slice(0, 16).map((img, i) => (
                        <div
                          key={i}
                          className="rounded-xl border overflow-hidden group relative"
                          style={{ borderColor: "var(--border-subtle)", backgroundColor: "var(--bg-canvas)" }}
                        >
                          <img
                            src={img.url}
                            alt={img.alt || "Scraped media"}
                            loading="lazy"
                            className="w-full h-24 object-cover bg-black/40"
                          />
                          <div className="p-1.5 flex items-center justify-between gap-1">
                            <span className="text-[9.5px] truncate flex-1" style={{ color: "var(--text-muted)" }}>
                              {img.alt || "Image"}
                            </span>
                            <button
                              type="button"
                              onClick={() =>
                                void handoffToStoryboard({
                                  title: img.alt || `Web Ref · ${selectedSnapshot.domain}`,
                                  cardType: "web",
                                  body: `Captured from ${selectedSnapshot.url}\nImage: ${img.url}`,
                                  dataJson: { url: img.url, source: "pulse_browser" },
                                })
                              }
                              className="px-1.5 py-0.5 rounded bg-amber-500/15 text-amber-300 text-[9.5px] font-medium cursor-pointer hover:bg-amber-500/25 shrink-0"
                              title="Pin into active Storyboard"
                            >
                              + Board
                            </button>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>

                {/* Scraped Links */}
                <div className="space-y-2 pt-2">
                  <div className="flex items-center justify-between">
                    <span className="text-[11px] font-semibold flex items-center gap-1.5">
                      <Link2 className="w-3.5 h-3.5 text-cyan-400" />
                      Links ({filteredLinks.length})
                    </span>
                    <button
                      type="button"
                      onClick={() => setOnlyExternalLinks((v) => !v)}
                      className="text-[10px] px-2 py-0.5 rounded-md border cursor-pointer"
                      style={{
                        borderColor: onlyExternalLinks ? "rgba(6,182,212,0.45)" : "var(--border-subtle)",
                        color: onlyExternalLinks ? "#22D3EE" : "var(--text-muted)",
                      }}
                    >
                      {onlyExternalLinks ? "External Only" : "All Links"}
                    </button>
                  </div>
                  <div className="space-y-1">
                    {filteredLinks.slice(0, 40).map((lnk, idx) => (
                      <button
                        key={idx}
                        type="button"
                        onClick={() => lnk.url && onOpenUrl(lnk.url)}
                        className="w-full text-left px-2.5 py-1.5 rounded-lg border hover:border-cyan-500/40 cursor-pointer flex items-center justify-between gap-2"
                        style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                      >
                        <div className="min-w-0">
                          <div className="text-[11px] font-medium truncate">{lnk.text || lnk.url}</div>
                          <div className="text-[9.5px] font-mono truncate" style={{ color: "var(--text-muted)" }}>
                            {lnk.url}
                          </div>
                        </div>
                        <ExternalLink className="w-3 h-3 shrink-0 opacity-50" />
                      </button>
                    ))}
                  </div>
                </div>
              </div>
            )}

            {subTab === "flows" && (
              <div className="space-y-3">
                {/* Pulse Ecosystem Handoff Hub */}
                <div
                  className="p-3 rounded-xl border space-y-2"
                  style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                >
                  <div className="text-[11px] font-semibold flex items-center gap-1.5">
                    <Sparkles className="w-3.5 h-3.5 text-cyan-400" />
                    Send Trend Intel Into Pulse Workflows
                  </div>
                  <div className="grid grid-cols-1 gap-1.5">
                    <button
                      type="button"
                      onClick={handleAnalyzeInAi}
                      className="w-full flex items-center gap-2.5 px-3 py-2 rounded-xl border text-left cursor-pointer hover:border-emerald-500/45 transition-colors"
                      style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                    >
                      <Bot className="w-4 h-4 text-emerald-400 shrink-0" />
                      <div className="min-w-0">
                        <div className="text-[11.5px] font-semibold">Analyze Trends in Local/Cloud AI Studio</div>
                        <div className="text-[10px]" style={{ color: "var(--text-muted)" }}>
                          Generate hooks, trend synthesis & action plan from this scrape
                        </div>
                      </div>
                    </button>
                    <button
                      type="button"
                      onClick={handleDraftCaption}
                      className="w-full flex items-center gap-2.5 px-3 py-2 rounded-xl border text-left cursor-pointer hover:border-rose-500/45 transition-colors"
                      style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                    >
                      <FilePenLine className="w-4 h-4 text-rose-400 shrink-0" />
                      <div className="min-w-0">
                        <div className="text-[11.5px] font-semibold">Draft Viral Post → Caption Vault</div>
                        <div className="text-[10px]" style={{ color: "var(--text-muted)" }}>
                          Pre-fill hook, trend points & scraped hashtags ready for Social Split-View
                        </div>
                      </div>
                    </button>
                    <button
                      type="button"
                      onClick={() => void handleSaveToScratchpad()}
                      className="w-full flex items-center gap-2.5 px-3 py-2 rounded-xl border text-left cursor-pointer hover:border-indigo-500/45 transition-colors"
                      style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                    >
                      <FileText className="w-4 h-4 text-indigo-400 shrink-0" />
                      <div className="min-w-0">
                        <div className="text-[11.5px] font-semibold">Save Markdown Brief → Scratchpad & Brain</div>
                        <div className="text-[10px]" style={{ color: "var(--text-muted)" }}>
                          Indexed into semantic memory so AI & Synapse Margin remember it
                        </div>
                      </div>
                    </button>
                    <button
                      type="button"
                      onClick={handleCreateTask}
                      className="w-full flex items-center gap-2.5 px-3 py-2 rounded-xl border text-left cursor-pointer hover:border-amber-500/45 transition-colors"
                      style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                    >
                      <ListTodo className="w-4 h-4 text-amber-400 shrink-0" />
                      <div className="min-w-0">
                        <div className="text-[11.5px] font-semibold">Create Follow-Up Task → Today</div>
                        <div className="text-[10px]" style={{ color: "var(--text-muted)" }}>
                          Turn this discovery into a scheduled priority with source link
                        </div>
                      </div>
                    </button>
                    {activeTab && activeTab.url !== "pulse://newtab" && (
                      <button
                        type="button"
                        onClick={async () => {
                          try {
                            const card = await api.browserCaptureScreenshot(activeTab.id);
                            pushToast(`Snipped "${card.title}" into Storyboard!`, "success");
                          } catch (err) {
                            pushToast(`Screenshot failed: ${String(err)}`, "error");
                          }
                        }}
                        className="w-full flex items-center gap-2.5 px-3 py-2 rounded-xl border text-left cursor-pointer hover:border-amber-500/45 transition-colors"
                        style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                      >
                        <Camera className="w-4 h-4 text-amber-400 shrink-0" />
                        <div className="min-w-0">
                          <div className="text-[11.5px] font-semibold">Snip Live Page → Storyboard Card</div>
                          <div className="text-[10px]" style={{ color: "var(--text-muted)" }}>
                            Capture crisp native screenshot straight into your Studio canvas
                          </div>
                        </div>
                      </button>
                    )}
                    <button
                      type="button"
                      disabled={creatingMonitor}
                      onClick={() => void handleScheduleMonitorAutomation()}
                      className="w-full flex items-center gap-2.5 px-3 py-2 rounded-xl border text-left cursor-pointer hover:border-cyan-500/45 transition-colors disabled:opacity-50"
                      style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                    >
                      <Clapperboard className="w-4 h-4 text-cyan-400 shrink-0" />
                      <div className="min-w-0">
                        <div className="text-[11.5px] font-semibold">
                          {creatingMonitor ? "Creating Trend Monitor..." : "Schedule 6h Trend Monitor → Automation"}
                        </div>
                        <div className="text-[10px]" style={{ color: "var(--text-muted)" }}>
                          Builds Cron: Scrape URL → AI Trend Diff Digest → Native Notification
                        </div>
                      </div>
                    </button>
                  </div>
                </div>

                {/* Snapshot History */}
                <div className="space-y-1.5">
                  <div className="text-[11px] font-semibold flex items-center gap-1.5">
                    <Clock className="w-3.5 h-3.5 opacity-70" />
                    Saved Snapshots ({scrapeSnapshots.length})
                  </div>
                  {scrapeSnapshots.map((snap) => {
                    const isSel = selectedSnapshot?.id === snap.id;
                    return (
                      <div
                        key={snap.id}
                        className="p-2 rounded-xl border flex items-center justify-between gap-2 cursor-pointer transition-colors"
                        style={{
                          backgroundColor: isSel ? "rgba(6,182,212,0.1)" : "var(--bg-canvas)",
                          borderColor: isSel ? "rgba(6,182,212,0.45)" : "var(--border-subtle)",
                        }}
                        onClick={() => setActiveScrapeSnapshotId(snap.id)}
                      >
                        <div className="min-w-0 flex-1">
                          <div className="text-[11.5px] font-medium truncate">{snap.title}</div>
                          <div className="text-[10px] font-mono truncate" style={{ color: "var(--text-muted)" }}>
                            {snap.domain} · {snap.items_count} items · {snap.created_at.slice(5, 16).replace("T", " ")}
                          </div>
                        </div>
                        <button
                          type="button"
                          onClick={async (e) => {
                            e.stopPropagation();
                            await api.browserDeleteScrapeSnapshot(snap.id);
                            await refreshBrowser();
                            pushToast("Deleted scrape snapshot", "info");
                          }}
                          className="p-1 rounded hover:bg-rose-500/15 hover:text-rose-400 cursor-pointer shrink-0"
                          style={{ color: "var(--text-muted)" }}
                          title="Delete snapshot"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    );
                  })}
                </div>
              </div>
            )}
          </>
        )}
      </div>
    </aside>
  );
};
