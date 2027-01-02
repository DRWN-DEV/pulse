import React, { useEffect, useRef, useState } from "react";
import {
  Check,
  Download,
  ExternalLink,
  Film,
  KeyRound,
  Layers,
  Loader2,
  Play,
  Search,
  Sparkles,
  Wand2,
} from "lucide-react";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type {
  BrollSearchResponse,
  BrollSuggestionSlot,
  BrollVideoItem,
  VideoEditProject,
} from "../../types";

interface Props {
  activeProjectId: string | null;
  playhead: number;
  onImportedToTimeline: (updatedProject: VideoEditProject) => void;
}

const TRENDING_KEYWORDS = [
  "city night",
  "coding laptop",
  "ocean waves",
  "coffee",
  "technology",
  "space",
  "car driving",
  "nature forest",
  "abstract neon",
  "studio lights",
];

const SOURCE_BADGE_COLORS: Record<string, string> = {
  mixkit: "#22D3EE",
  coverr: "#A855F7",
  wikimedia: "#10B981",
  archive: "#F59E0B",
  pexels: "#14B8A6",
  pixabay: "#38BDF8",
  custom_url: "#F43F5E",
};

const BrollFeedCard: React.FC<{
  item: BrollVideoItem;
  busyId: string | null;
  doneId: string | null;
  targetTimeSec: number;
  hasProject: boolean;
  onImport: (item: BrollVideoItem, addToTimeline: boolean, track: number) => void;
}> = ({ item, busyId, doneId, targetTimeSec, hasProject, onImport }) => {
  const [hovering, setHovering] = useState(false);
  const [playingPreview, setPlayingPreview] = useState(false);
  const vidRef = useRef<HTMLVideoElement | null>(null);
  const isBusy = busyId === item.id;
  const isDone = doneId === item.id;
  const accent = SOURCE_BADGE_COLORS[item.source] ?? "#22D3EE";

  useEffect(() => {
    const v = vidRef.current;
    if (!v) return;
    if (hovering || playingPreview) {
      void v.play().catch(() => {});
    } else {
      v.pause();
    }
  }, [hovering, playingPreview]);

  return (
    <div
      onMouseEnter={() => setHovering(true)}
      onMouseLeave={() => {
        setHovering(false);
        setPlayingPreview(false);
      }}
      className="rounded-xl border border-white/10 bg-[#080e19] hover:border-cyan-400/45 overflow-hidden flex flex-col transition-all group"
    >
      {/* Interactive Video Preview Area */}
      <div className="relative aspect-video bg-black overflow-hidden">
        {hovering || playingPreview ? (
          <video
            ref={vidRef}
            src={item.preview_url}
            poster={item.thumbnail_url ?? undefined}
            muted
            loop
            playsInline
            preload="metadata"
            className="w-full h-full object-cover"
          />
        ) : item.thumbnail_url ? (
          <img
            src={item.thumbnail_url}
            alt={item.title}
            loading="lazy"
            className="w-full h-full object-cover group-hover:scale-105 transition-transform duration-300"
          />
        ) : (
          <video
            src={item.preview_url}
            muted
            playsInline
            preload="metadata"
            className="w-full h-full object-cover opacity-80"
          />
        )}

        {/* Top Source & Resolution Badges */}
        <div className="absolute top-1.5 left-1.5 right-1.5 flex items-center justify-between gap-1 pointer-events-none">
          <span
            className="px-1.5 py-0.5 rounded text-[8.5px] font-mono font-bold uppercase backdrop-blur-md border"
            style={{
              backgroundColor: "rgba(3, 8, 16, 0.78)",
              borderColor: `${accent}66`,
              color: accent,
            }}
          >
            {item.source}
          </span>
          <span className="px-1.5 py-0.5 rounded bg-black/75 text-[8.5px] font-mono text-slate-200">
            {item.width && item.height ? `${item.width}×${item.height}` : "HD"}
            {item.duration_secs ? ` · ${Math.round(item.duration_secs)}s` : ""}
          </span>
        </div>

        {/* Manual Play Preview Button for touch/click */}
        {!hovering && !playingPreview && (
          <button
            type="button"
            onClick={() => setPlayingPreview(true)}
            className="absolute inset-0 m-auto w-9 h-9 rounded-full bg-black/60 border border-white/25 text-white flex items-center justify-center opacity-80 group-hover:opacity-100 cursor-pointer"
            title="Preview B-Roll Clip"
          >
            <Play className="w-4 h-4 ml-0.5" />
          </button>
        )}
      </div>

      {/* Metadata & 1-Click Actions */}
      <div className="p-2.5 flex-1 flex flex-col justify-between gap-2">
        <div className="space-y-0.5">
          <div className="font-semibold text-[11.5px] text-slate-100 line-clamp-1" title={item.title}>
            {item.title}
          </div>
          <div className="flex items-center justify-between text-[9.5px] text-slate-400">
            <span className="truncate">{item.license}</span>
            {item.page_url && (
              <button
                type="button"
                onClick={() => void api.openExternal(item.page_url!)}
                className="text-slate-400 hover:text-cyan-300 cursor-pointer shrink-0"
                title="Open original source page"
              >
                <ExternalLink className="w-3 h-3" />
              </button>
            )}
          </div>
        </div>

        <div className="flex items-center gap-1.5">
          {hasProject && (
            <button
              type="button"
              disabled={isBusy}
              onClick={() => onImport(item, true, 1)}
              className="flex-1 py-1.5 px-2 rounded-lg holo-cta text-[10px] font-semibold flex items-center justify-center gap-1 cursor-pointer disabled:opacity-45"
              title={`Download to Vault & drop directly onto Track V2 B-Roll @ ${targetTimeSec.toFixed(1)}s`}
            >
              {isBusy ? (
                <Loader2 className="w-3 h-3 animate-spin" />
              ) : isDone ? (
                <Check className="w-3 h-3" />
              ) : (
                <Layers className="w-3 h-3" />
              )}
              <span>{isBusy ? "Fetching..." : isDone ? "On V2!" : `+ V2 @ ${targetTimeSec.toFixed(0)}s`}</span>
            </button>
          )}
          <button
            type="button"
            disabled={isBusy}
            onClick={() => onImport(item, false, 0)}
            className="py-1.5 px-2 rounded-lg border border-white/15 bg-white/5 hover:bg-white/12 text-slate-200 text-[10px] font-semibold flex items-center justify-center gap-1 cursor-pointer disabled:opacity-45"
            title="Download MP4 straight to Downloads/Pulse B-Roll + Local Vault"
          >
            <Download className="w-3 h-3" />
            <span>{hasProject ? "Save" : "Download MP4"}</span>
          </button>
        </div>
      </div>
    </div>
  );
};

export const BrollFinderPanel: React.FC<Props> = ({
  activeProjectId,
  playhead,
  onImportedToTimeline,
}) => {
  const { pushToast, refreshEditor } = usePulse();
  const [query, setQuery] = useState("city night");
  const [orientation, setOrientation] = useState<"all" | "landscape" | "portrait">("all");
  const [sourceFilter, setSourceFilter] = useState("all");
  const [searching, setSearching] = useState(false);
  const [result, setResult] = useState<BrollSearchResponse | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [doneId, setDoneId] = useState<string | null>(null);

  // AI Auto-B-Roll Matcher state
  const [suggestions, setSuggestions] = useState<BrollSuggestionSlot[]>([]);
  const [loadingSuggestions, setLoadingSuggestions] = useState(false);
  const [targetTimeSec, setTargetTimeSec] = useState<number>(playhead);

  // Optional API Key Drawer (Pexels / Pixabay 4K boost)
  const [showKeyPanel, setShowKeyPanel] = useState(false);
  const [pexelsKey, setPexelsKey] = useState("");
  const [pixabayKey, setPixabayKey] = useState("");

  useEffect(() => {
    setTargetTimeSec(playhead);
  }, [playhead]);

  const runSearch = async (
    qOverride?: string,
    orientOverride?: string,
    srcOverride?: string
  ) => {
    const q = (qOverride ?? query).trim();
    if (!q) return;
    if (qOverride !== undefined) setQuery(q);
    setSearching(true);
    try {
      const resp = await api.editorSearchBroll(
        q,
        orientOverride ?? orientation,
        srcOverride ?? sourceFilter,
        24
      );
      setResult(resp);
      if (resp.items.length === 0) {
        pushToast(
          `No clips found for "${q}" — try a broader 1–2 word visual keyword (e.g. "city", "ocean", "laptop") or paste a direct webpage URL.`,
          "info"
        );
      }
    } catch (e) {
      pushToast(`B-Roll search failed: ${String(e)}`, "error");
    } finally {
      setSearching(false);
    }
  };

  // Initial instant feed on first open
  useEffect(() => {
    void runSearch("city night");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleImport = async (item: BrollVideoItem, addToTimeline: boolean, track: number) => {
    setBusyId(item.id);
    try {
      const res = await api.editorImportBroll({
        downloadUrl: item.download_url,
        fallbackPreviewUrl: item.preview_url,
        title: item.title,
        saveToDownloads: true,
        projectId: addToTimeline ? activeProjectId : null,
        track,
        atSec: addToTimeline ? targetTimeSec : null,
      });
      setDoneId(item.id);
      window.setTimeout(() => setDoneId(null), 2600);
      if (res.project) {
        onImportedToTimeline(res.project);
        await refreshEditor();
        pushToast(
          `Dropped "${item.title}" onto Track V2 @ ${targetTimeSec.toFixed(1)}s & saved to Downloads/Pulse B-Roll!`,
          "success"
        );
      } else {
        pushToast(
          `Downloaded "${item.title}" to ${res.downloads_path ?? "Local Vault"}!`,
          "success"
        );
      }
    } catch (e) {
      pushToast(`B-Roll download failed: ${String(e)}`, "error");
    } finally {
      setBusyId(null);
    }
  };

  const handleAiSuggest = async () => {
    if (!activeProjectId) return;
    setLoadingSuggestions(true);
    try {
      const slots = await api.editorSuggestBroll(activeProjectId);
      setSuggestions(slots);
      if (slots.length > 0) {
        setTargetTimeSec(slots[0].time_sec);
        void runSearch(slots[0].search_query);
        pushToast(`DARWIN suggested ${slots.length} timestamped B-Roll shots for your edit!`, "success");
      }
    } catch (e) {
      pushToast(`AI B-Roll matcher failed: ${String(e)}`, "error");
    } finally {
      setLoadingSuggestions(false);
    }
  };

  const handleSaveKeys = async () => {
    try {
      if (pexelsKey.trim()) await api.editorSaveBrollApiKey("pexels", pexelsKey.trim());
      if (pixabayKey.trim()) await api.editorSaveBrollApiKey("pixabay", pixabayKey.trim());
      setPexelsKey("");
      setPixabayKey("");
      setShowKeyPanel(false);
      pushToast("Saved stock API key(s) in OS Credential Manager! Re-searching...", "success");
      void runSearch();
    } catch (e) {
      pushToast(`Failed saving key: ${String(e)}`, "error");
    }
  };

  return (
    <div className="h-full overflow-y-auto p-4 space-y-4 bg-[#05080f]">
      {/* Top Search & Multi-Engine Scraper Header */}
      <div className="rounded-2xl border border-cyan-500/25 bg-[#080f1a] p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="font-bold text-[15px] flex items-center gap-2 text-slate-50">
              <Film className="w-4 h-4 text-cyan-400" />
              <span>Multi-Source B-Roll Finder &amp; Video Scraper</span>
            </h2>
            <p className="text-[11px] text-slate-400 mt-0.5">
              Enter any keyword (or paste ANY webpage URL) to scrape live playable B-Roll feeds from Mixkit, Coverr, Wikimedia Commons, Internet Archive &amp; optional 4K Pexels/Pixabay — hover to preview, 1-click download or drop straight onto Track V2!
            </p>
          </div>

          <div className="flex items-center gap-1.5">
            {activeProjectId && (
              <button
                type="button"
                disabled={loadingSuggestions}
                onClick={() => void handleAiSuggest()}
                className="px-3 py-1.5 rounded-xl border border-fuchsia-400/40 bg-fuchsia-500/15 hover:bg-fuchsia-500/25 text-fuchsia-200 text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-45"
              >
                {loadingSuggestions ? (
                  <Loader2 className="w-3.5 h-3.5 animate-spin" />
                ) : (
                  <Wand2 className="w-3.5 h-3.5" />
                )}
                <span>AI Match B-Roll to Script</span>
              </button>
            )}
            <button
              type="button"
              onClick={() => setShowKeyPanel((v) => !v)}
              className="px-2.5 py-1.5 rounded-xl border border-white/12 hover:bg-white/5 text-[10.5px] font-mono text-slate-300 flex items-center gap-1 cursor-pointer"
              title="Optional: add free Pexels / Pixabay API keys for 4K stock libraries"
            >
              <KeyRound className="w-3 h-3 text-amber-300" />
              <span>
                4K API Boost
                {(result?.has_pexels_key || result?.has_pixabay_key) ? " (ON)" : ""}
              </span>
            </button>
          </div>
        </div>

        {/* Search Bar */}
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void runSearch();
          }}
          className="flex flex-wrap items-center gap-2"
        >
          <div className="flex-1 min-w-[240px] flex items-center gap-2 px-3 py-2 rounded-xl border border-cyan-400/30 bg-[#04080f] focus-within:border-cyan-400">
            <Search className="w-4 h-4 text-cyan-400 shrink-0" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search B-Roll keyword (e.g. 'tokyo night rain', 'typing laptop') or paste any https:// video page URL..."
              className="flex-1 bg-transparent text-[12px] outline-none text-slate-100"
            />
          </div>

          <select
            value={orientation}
            onChange={(e) => {
              const next = e.target.value as "all" | "landscape" | "portrait";
              setOrientation(next);
              void runSearch(query, next, sourceFilter);
            }}
            className="px-2.5 py-2 rounded-xl border border-white/12 bg-[#04080f] text-[11px] font-mono outline-none"
          >
            <option value="all">All Ratios</option>
            <option value="landscape">16:9 Landscape</option>
            <option value="portrait">9:16 Portrait</option>
          </select>

          <select
            value={sourceFilter}
            onChange={(e) => {
              const next = e.target.value;
              setSourceFilter(next);
              void runSearch(query, orientation, next);
            }}
            className="px-2.5 py-2 rounded-xl border border-white/12 bg-[#04080f] text-[11px] font-mono outline-none"
          >
            <option value="all">All Engines</option>
            <option value="mixkit">Mixkit (HD Free)</option>
            <option value="coverr">Coverr (HD Free)</option>
            <option value="wikimedia">Wikimedia (4K/HD)</option>
            <option value="archive">Internet Archive</option>
            <option value="pexels">Pexels (API Key)</option>
            <option value="pixabay">Pixabay (API Key)</option>
          </select>

          <button
            type="submit"
            disabled={searching || !query.trim()}
            className="px-4 py-2 rounded-xl holo-cta text-[11.5px] font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-45"
          >
            {searching ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Sparkles className="w-3.5 h-3.5" />}
            <span>{searching ? "Scraping..." : "Find B-Roll"}</span>
          </button>
        </form>

        {/* Trending Quick Keyword Chips */}
        <div className="flex flex-wrap items-center gap-1.5">
          <span className="text-[9.5px] font-mono uppercase text-slate-500">Quick:</span>
          {TRENDING_KEYWORDS.map((kw) => (
            <button
              key={kw}
              type="button"
              onClick={() => void runSearch(kw)}
              className="px-2 py-0.5 rounded-full border border-white/10 bg-white/[0.03] hover:border-cyan-400/45 hover:text-cyan-200 text-[10px] text-slate-300 cursor-pointer transition-colors"
            >
              {kw}
            </button>
          ))}
        </div>

        {/* Optional Encrypted Pexels / Pixabay Free API Keys Panel */}
        {showKeyPanel && (
          <div className="p-3 rounded-xl border border-amber-400/30 bg-amber-500/8 space-y-2 text-[11px]">
            <div className="font-semibold text-amber-200">
              Optional Free 4K Stock Boost (Stored Encrypted in Windows Credential Manager)
            </div>
            <p className="text-[10px] text-slate-300">
              Mixkit, Coverr, Wikimedia &amp; Internet Archive already work with zero keys. Add free keys from pexels.com/api or pixabay.com/api/docs to also merge 4K Pexels &amp; Pixabay footage!
            </p>
            <div className="grid grid-cols-1 md:grid-cols-2 gap-2">
              <input
                type="password"
                value={pexelsKey}
                onChange={(e) => setPexelsKey(e.target.value)}
                placeholder={result?.has_pexels_key ? "Pexels key saved (paste to replace)" : "Paste Pexels API Key..."}
                className="px-2.5 py-1.5 rounded-lg border border-white/15 bg-[#04080f] text-[11px] outline-none"
              />
              <input
                type="password"
                value={pixabayKey}
                onChange={(e) => setPixabayKey(e.target.value)}
                placeholder={result?.has_pixabay_key ? "Pixabay key saved (paste to replace)" : "Paste Pixabay API Key..."}
                className="px-2.5 py-1.5 rounded-lg border border-white/15 bg-[#04080f] text-[11px] outline-none"
              />
            </div>
            <div className="flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setShowKeyPanel(false)}
                className="px-2.5 py-1 rounded-lg border border-white/15 text-[10.5px] cursor-pointer"
              >
                Cancel
              </button>
              <button
                type="button"
                onClick={() => void handleSaveKeys()}
                className="px-3 py-1 rounded-lg bg-amber-400 text-slate-950 font-semibold text-[10.5px] cursor-pointer"
              >
                Save Keys &amp; Refresh Feed
              </button>
            </div>
          </div>
        )}
      </div>

      {/* AI Auto-B-Roll Script Matcher Suggestions */}
      {suggestions.length > 0 && (
        <div className="rounded-2xl border border-fuchsia-500/30 bg-fuchsia-500/8 p-3 space-y-2">
          <div className="flex items-center justify-between text-[11px]">
            <span className="font-semibold text-fuchsia-200 flex items-center gap-1.5">
              <Wand2 className="w-3.5 h-3.5" /> AI Script-Matched B-Roll Shot List (Click any shot to search &amp; target V2 timestamp)
            </span>
            <span className="text-[10px] font-mono text-fuchsia-300">
              Drop Target: V2 @ {targetTimeSec.toFixed(1)}s
            </span>
          </div>
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-2">
            {suggestions.map((slot, idx) => (
              <button
                key={idx}
                type="button"
                onClick={() => {
                  setTargetTimeSec(slot.time_sec);
                  void runSearch(slot.search_query);
                }}
                className="p-2 rounded-xl border border-fuchsia-400/25 bg-[#090d18] hover:border-cyan-400/60 text-left cursor-pointer transition-all space-y-0.5"
              >
                <div className="flex items-center justify-between text-[9.5px] font-mono text-cyan-300">
                  <span>@ {slot.time_sec.toFixed(1)}s</span>
                  <span>{slot.duration_sec.toFixed(1)}s</span>
                </div>
                <div className="font-semibold text-[11px] text-slate-100 truncate">
                  “{slot.search_query}”
                </div>
                <div className="text-[9.5px] text-slate-400 line-clamp-1">{slot.context_line}</div>
              </button>
            ))}
          </div>
        </div>
      )}

      {/* Feed Status Telemetry */}
      {result && (
        <div className="flex flex-wrap items-center justify-between gap-2 text-[10.5px] font-mono text-slate-400 px-1">
          <span>
            Found <strong className="text-cyan-300">{result.items.length}</strong> playable B-Roll clips for “{result.query}” in {result.elapsed_ms}ms
          </span>
          <div className="flex flex-wrap items-center gap-1.5">
            {Object.entries(result.source_counts).map(([src, count]) => (
              <span
                key={src}
                className="px-1.5 py-0.5 rounded border border-white/10 bg-white/[0.03] text-[9.5px]"
                style={{ color: SOURCE_BADGE_COLORS[src] ?? "#94A3B8" }}
              >
                {src}: {count}
              </span>
            ))}
          </div>
        </div>
      )}

      {/* Live Video Feed Grid */}
      {searching && !result ? (
        <div className="py-16 flex flex-col items-center justify-center gap-2 text-slate-400">
          <Loader2 className="w-6 h-6 text-cyan-400 animate-spin" />
          <span className="text-xs font-mono">Scraping Mixkit, Coverr, Wikimedia &amp; Archive concurrently...</span>
        </div>
      ) : (
        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 gap-3 pb-4">
          {(result?.items ?? []).map((item) => (
            <BrollFeedCard
              key={item.id}
              item={item}
              busyId={busyId}
              doneId={doneId}
              targetTimeSec={targetTimeSec}
              hasProject={Boolean(activeProjectId)}
              onImport={(it, addTl, tr) => void handleImport(it, addTl, tr)}
            />
          ))}
        </div>
      )}
    </div>
  );
};
