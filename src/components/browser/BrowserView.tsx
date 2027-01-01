import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowLeft,
  ArrowRight,
  BookOpen,
  Camera,
  Columns,
  Contrast,
  ExternalLink,
  Globe,
  Home,
  LayoutPanelTop,
  Lock,
  MoonStar,
  Pin,
  Plus,
  Radar,
  RefreshCw,
  Search,
  Shield,
  ShieldAlert,
  ShieldCheck,
  ShieldOff,
  SlidersHorizontal,
  Sparkles,
  Star,
  Terminal,
  Trash2,
  Volume2,
  VolumeX,
  X,
  Zap,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type { BrowserHistoryEntry } from "../../types";
import { ScrapeIntelligenceDrawer } from "./ScrapeIntelligenceDrawer";

const NEWTAB_URL = "pulse://newtab";

const QUICK_SEARCH_ENGINES = [
  { id: "google", label: "Google" },
  { id: "duckduckgo", label: "DuckDuckGo" },
  { id: "brave", label: "Brave" },
  { id: "perplexity", label: "Perplexity" },
  { id: "youtube", label: "YouTube" },
  { id: "github", label: "GitHub" },
  { id: "reddit", label: "Reddit" },
];

function extractDomain(rawUrl: string): string {
  try {
    return new URL(rawUrl).hostname.replace(/^www\./, "");
  } catch {
    return "";
  }
}

export const BrowserView: React.FC = () => {
  const {
    section,
    setSection,
    browserTabs,
    activeBrowserTabId,
    selectBrowserTab,
    createBrowserTab,
    closeBrowserTab,
    browserSettings,
    updateBrowserSettings,
    adBlockStats,
    browserBookmarks,
    scrapeSnapshots,
    browserScraperOpen,
    setBrowserScraperOpen,
    setBrowserCustomizeOpen,
    setActiveScrapeSnapshotId,
    refreshBrowser,
    refreshTrends,
    pushToast,
  } = usePulse();

  const activeTab = useMemo(
    () =>
      browserTabs.find((t) => t.id === activeBrowserTabId) ??
      browserTabs.find((t) => t.is_active) ??
      browserTabs[0] ??
      null,
    [activeBrowserTabId, browserTabs]
  );

  const isNewTab = !activeTab || activeTab.url === NEWTAB_URL;
  const isSleeping = activeTab?.runtime_state === "sleeping";
  const currentDomain = activeTab && !isNewTab ? extractDomain(activeTab.url) : "";
  const isDomainAllowlisted = Boolean(
    currentDomain &&
      browserSettings.allowlisted_domains.some(
        (d) => currentDomain === d || currentDomain.endsWith(`.${d}`)
      )
  );

  const [omnibox, setOmnibox] = useState("");
  const [omniboxFocused, setOmniboxFocused] = useState(false);
  const [newTabSearch, setNewTabSearch] = useState("");
  const [historyHits, setHistoryHits] = useState<BrowserHistoryEntry[]>([]);
  const [shieldBarOpen, setShieldBarOpen] = useState(false);
  const [findBarOpen, setFindBarOpen] = useState(false);
  const [findQuery, setFindQuery] = useState("");
  const [snipping, setSnipping] = useState(false);
  const [quickScraping, setQuickScraping] = useState(false);
  const [addingDial, setAddingDial] = useState(false);
  const [dialTitle, setDialTitle] = useState("");
  const [dialUrl, setDialUrl] = useState("");

  const dockRef = useRef<HTMLDivElement | null>(null);
  const lastBoundsKeyRef = useRef<string>("");
  const activeIdRef = useRef<string | null>(null);
  const omniboxRef = useRef<HTMLInputElement | null>(null);

  // Sync omnibox text with active tab URL when user isn't typing
  useEffect(() => {
    if (!omniboxFocused) {
      setOmnibox(isNewTab ? "" : activeTab?.url ?? "");
    }
  }, [activeTab?.id, activeTab?.url, isNewTab, omniboxFocused]);

  // Query browsing history when typing in omnibox
  useEffect(() => {
    if (!omniboxFocused || !omnibox.trim()) {
      setHistoryHits([]);
      return;
    }
    const timer = window.setTimeout(() => {
      void api
        .browserListHistory(omnibox.trim(), 6)
        .then(setHistoryHits)
        .catch(() => setHistoryHits([]));
    }, 90);
    return () => window.clearTimeout(timer);
  }, [omnibox, omniboxFocused]);

  const measureBounds = useCallback(() => {
    const el = dockRef.current;
    if (!el) return null;
    const rect = el.getBoundingClientRect();
    if (rect.width < 40 || rect.height < 40) return null;
    return {
      x: Math.round(rect.left),
      y: Math.round(rect.top),
      width: Math.round(rect.width),
      height: Math.round(rect.height),
    };
  }, []);

  // Ensure there's always at least 1 tab when entering Browser (skip if a tab is already selected/creating)
  useEffect(() => {
    if (section === "browser" && browserTabs.length === 0 && !activeBrowserTabId) {
      void createBrowserTab(NEWTAB_URL, "New Tab");
    }
  }, [activeBrowserTabId, browserTabs.length, createBrowserTab, section]);

  // AI / Pulse-NOCA automatic hibernated-tab wake listener
  useEffect(() => {
    const wakeById = (tabId: string) => {
      if (!tabId) return;
      selectBrowserTab(tabId);
      const attemptWake = (triesLeft: number) => {
        const bounds = measureBounds();
        if (!bounds) {
          if (triesLeft > 0) {
            window.setTimeout(() => attemptWake(triesLeft - 1), 90);
          }
          return;
        }
        activeIdRef.current = tabId;
        lastBoundsKeyRef.current = `${tabId}:${bounds.x},${bounds.y},${bounds.width},${bounds.height}`;
        void api
          .browserActivateTab(tabId, bounds)
          .then(() => refreshBrowser())
          .catch(() => {});
      };
      window.setTimeout(() => attemptWake(8), 30);
    };

    const pendingWake = sessionStorage.getItem("pulse:pending_wake_tab");
    if (pendingWake && section === "browser") {
      sessionStorage.removeItem("pulse:pending_wake_tab");
      wakeById(pendingWake);
    }

    const onWakeEv = (ev: Event) => {
      const tabId = (ev as CustomEvent<{ tabId?: string }>).detail?.tabId;
      if (tabId) {
        sessionStorage.removeItem("pulse:pending_wake_tab");
        wakeById(tabId);
      }
    };
    window.addEventListener("pulse:wake-browser-tab", onWakeEv);
    return () => window.removeEventListener("pulse:wake-browser-tab", onWakeEv);
  }, [measureBounds, refreshBrowser, section, selectBrowserTab]);

  // Native WebView2 activation & live ResizeObserver bounds synchronization
  useEffect(() => {
    if (section !== "browser") {
      void api.browserHideAll();
      return;
    }
    if (!activeTab || isNewTab || isSleeping) {
      void api.browserHideAll();
      activeIdRef.current = null;
      lastBoundsKeyRef.current = "";
      return;
    }

    let cancelled = false;
    let rafId: number | null = null;

    const activateOrSync = (forceActivate: boolean) => {
      if (cancelled) return;
      const bounds = measureBounds();
      if (!bounds) return;
      const key = `${activeTab.id}:${bounds.x},${bounds.y},${bounds.width},${bounds.height}`;
      if (!forceActivate && key === lastBoundsKeyRef.current && activeIdRef.current === activeTab.id) {
        return;
      }
      lastBoundsKeyRef.current = key;
      if (forceActivate || activeIdRef.current !== activeTab.id) {
        activeIdRef.current = activeTab.id;
        void api.browserActivateTab(activeTab.id, bounds).catch(() => {});
      } else {
        void api.browserSyncBounds(bounds).catch(() => {});
      }
    };

    const scheduleSync = () => {
      if (rafId !== null) window.cancelAnimationFrame(rafId);
      rafId = window.requestAnimationFrame(() => {
        rafId = null;
        activateOrSync(false);
      });
    };

    // Initial activation + multi-step settle retries so GSAP/ViewTransition entrance animations
    // never cause WebView2 activation to miss transient zero-width/unsettled bounds!
    const initTimer = window.setTimeout(() => activateOrSync(true), 25);
    const settleTimerA = window.setTimeout(() => activateOrSync(true), 140);
    const settleTimerB = window.setTimeout(() => activateOrSync(false), 340);

    const el = dockRef.current;
    const ro = el ? new ResizeObserver(scheduleSync) : null;
    if (el && ro) ro.observe(el);
    window.addEventListener("resize", scheduleSync);

    return () => {
      cancelled = true;
      window.clearTimeout(initTimer);
      window.clearTimeout(settleTimerA);
      window.clearTimeout(settleTimerB);
      if (rafId !== null) window.cancelAnimationFrame(rafId);
      ro?.disconnect();
      window.removeEventListener("resize", scheduleSync);
    };
  }, [
    activeTab?.id,
    activeTab?.url,
    isNewTab,
    isSleeping,
    section,
    browserScraperOpen,
    shieldBarOpen,
    findBarOpen,
    browserSettings.show_bookmarks_bar,
    browserSettings.tab_layout,
    browserSettings.compact_chrome,
    measureBounds,
  ]);

  // Browser keyboard shortcuts (Ctrl+T new tab, Ctrl+W close tab, Ctrl+L focus omnibox, Ctrl+F find)
  useEffect(() => {
    if (section !== "browser") return;
    const onKey = (e: KeyboardEvent) => {
      const mod = e.ctrlKey || e.metaKey;
      if (!mod) return;
      const key = e.key.toLowerCase();
      if (key === "t") {
        e.preventDefault();
        void createBrowserTab(NEWTAB_URL, "New Tab");
      } else if (key === "w" && activeTab) {
        e.preventDefault();
        void closeBrowserTab(activeTab.id);
      } else if (key === "l") {
        e.preventDefault();
        omniboxRef.current?.focus();
        omniboxRef.current?.select();
      } else if (key === "f" && !isNewTab) {
        e.preventDefault();
        setFindBarOpen((v) => !v);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [activeTab, closeBrowserTab, createBrowserTab, isNewTab, section]);

  const handleNavigate = useCallback(
    async (rawInput: string) => {
      const trimmed = rawInput.trim();
      if (!trimmed) return;
      const targetTabId =
        activeTab?.id ?? (await createBrowserTab(NEWTAB_URL, "New Tab"))?.id;
      if (!targetTabId) return;
      setOmniboxFocused(false);
      const bounds = measureBounds();
      try {
        await api.browserNavigateTab(targetTabId, trimmed, bounds);
        await refreshBrowser();
      } catch (err) {
        pushToast(`Navigation failed: ${String(err)}`, "error");
      }
    },
    [activeTab?.id, createBrowserTab, measureBounds, pushToast, refreshBrowser]
  );

  const matchingBookmark = useMemo(
    () => (activeTab && !isNewTab ? browserBookmarks.find((b) => b.url === activeTab.url) : null),
    [activeTab, browserBookmarks, isNewTab]
  );

  const handleToggleBookmark = async () => {
    if (!activeTab || isNewTab) return;
    if (matchingBookmark) {
      await api.browserDeleteBookmark(matchingBookmark.id);
      await refreshBrowser();
      pushToast("Removed bookmark", "info");
    } else {
      await api.browserUpsertBookmark({
        title: activeTab.title || currentDomain || activeTab.url,
        url: activeTab.url,
        folder: "Bookmarks",
        is_speed_dial: true,
      });
      await refreshBrowser();
      pushToast(`Bookmarked "${activeTab.title || currentDomain}"`, "success");
    }
  };

  const handleToggleDomainAllowlist = async () => {
    if (!currentDomain) return;
    const nextList = isDomainAllowlisted
      ? browserSettings.allowlisted_domains.filter((d) => d !== currentDomain)
      : [...browserSettings.allowlisted_domains, currentDomain];
    await updateBrowserSettings({ ...browserSettings, allowlisted_domains: nextList });
    pushToast(
      isDomainAllowlisted
        ? `Shield re-enabled on ${currentDomain}`
        : `Shield paused on ${currentDomain}`,
      "info"
    );
  };

  const handleQuickSnip = async () => {
    if (!activeTab || isNewTab) return;
    setSnipping(true);
    try {
      const card = await api.browserCaptureScreenshot(activeTab.id);
      pushToast(`Snipped "${card.title}" into active Storyboard!`, "success");
    } catch (err) {
      pushToast(`Snip failed: ${String(err)}`, "error");
    } finally {
      setSnipping(false);
    }
  };

  const handleQuickScrape = async () => {
    if (!activeTab || isNewTab) {
      setBrowserScraperOpen(!browserScraperOpen);
      return;
    }
    setBrowserScraperOpen(true);
    setQuickScraping(true);
    try {
      const snap = await api.browserScrapePage({ tabId: activeTab.id, url: activeTab.url });
      setActiveScrapeSnapshotId(snap.id);
      await refreshBrowser();
      pushToast(`Extracted ${snap.items_count} items & trends from ${snap.domain}`, "success");
    } catch (err) {
      pushToast(`Scrape failed: ${String(err)}`, "error");
    } finally {
      setQuickScraping(false);
    }
  };

  const handleAddSpeedDial = async (e: React.FormEvent) => {
    e.preventDefault();
    const u = dialUrl.trim();
    if (!u) return;
    const normalized = /^https?:\/\//i.test(u) ? u : `https://${u}`;
    const title = dialTitle.trim() || extractDomain(normalized) || normalized;
    await api.browserUpsertBookmark({
      title,
      url: normalized,
      folder: "Speed Dial",
      is_speed_dial: true,
    });
    setDialTitle("");
    setDialUrl("");
    setAddingDial(false);
    await refreshBrowser();
    pushToast(`Pinned "${title}" to Speed Dial`, "success");
  };

  const omniboxSuggestions = useMemo(() => {
    if (!omniboxFocused || !omnibox.trim()) return [];
    const q = omnibox.trim().toLowerCase();
    const bmHits = browserBookmarks
      .filter((b) => b.title.toLowerCase().includes(q) || b.url.toLowerCase().includes(q))
      .slice(0, 4)
      .map((b) => ({ title: b.title, url: b.url, kind: "bookmark" as const }));
    const hist = historyHits
      .filter((h) => !bmHits.some((b) => b.url === h.url))
      .slice(0, 4)
      .map((h) => ({ title: h.title || h.url, url: h.url, kind: "history" as const }));
    return [...bmHits, ...hist].slice(0, 6);
  }, [browserBookmarks, historyHits, omnibox, omniboxFocused]);

  const sortedTabs = useMemo(() => {
    const pinned = browserTabs.filter((t) => t.pinned);
    const regular = browserTabs.filter((t) => !t.pinned);
    return [...pinned, ...regular];
  }, [browserTabs]);

  const speedDialBookmarks = useMemo(
    () => browserBookmarks.filter((b) => b.is_speed_dial),
    [browserBookmarks]
  );

  const shieldEffectiveOff = browserSettings.adblock_level === "off" || isDomainAllowlisted;
  const compact = browserSettings.compact_chrome;

  return (
    <div className="h-full w-full flex flex-col overflow-hidden" style={{ backgroundColor: "var(--bg-canvas)" }}>
      {/* TOP HORIZONTAL TAB STRIP (hidden when user chooses Arc-style Sidebar Tabs) */}
      {browserSettings.tab_layout !== "sidebar" && (
        <div
          className={`flex items-center gap-1 px-2 border-b overflow-x-auto shrink-0 ${compact ? "h-8" : "h-9"}`}
          style={{
            backgroundColor: "var(--bg-shell)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <div className="flex items-center gap-1 flex-1 min-w-0 overflow-x-auto no-scrollbar">
            {sortedTabs.map((tab) => {
              const isAct = tab.id === activeTab?.id;
              const isTabNew = tab.url === NEWTAB_URL;
              const dotColor =
                tab.runtime_state === "active"
                  ? "#06B6D4"
                  : tab.runtime_state === "background"
                    ? "#10B981"
                    : tab.runtime_state === "sleeping"
                      ? "#64748B"
                      : "#818CF8";
              return (
                <div
                  key={tab.id}
                  onClick={() => selectBrowserTab(tab.id)}
                  className={`group flex items-center gap-1.5 rounded-lg border cursor-pointer transition-all shrink-0 ${
                    tab.pinned ? "px-2 py-1 max-w-[110px]" : "px-2.5 py-1 min-w-[130px] max-w-[215px]"
                  }`}
                  style={{
                    backgroundColor: isAct ? "var(--bg-surface)" : "transparent",
                    borderColor: isAct ? "rgba(6, 182, 212, 0.42)" : "transparent",
                    color: isAct ? "var(--text-primary)" : "var(--text-secondary)",
                  }}
                  title={`${tab.title} — ${tab.url}`}
                >
                  {tab.pinned ? (
                    <Pin className="w-3 h-3 text-cyan-400 shrink-0" />
                  ) : (
                    <span className="w-2 h-2 rounded-full shrink-0" style={{ backgroundColor: dotColor }} />
                  )}
                  <span className="text-[11.5px] font-medium truncate flex-1">
                    {isTabNew ? "Startpage" : tab.title || extractDomain(tab.url) || "Tab"}
                  </span>
                  {tab.blocked_count > 0 && !tab.pinned && (
                    <span className="text-[9px] font-mono px-1 rounded bg-emerald-500/15 text-emerald-400 shrink-0">
                      {tab.blocked_count}
                    </span>
                  )}
                  {tab.muted && (
                    <VolumeX className="w-3 h-3 text-rose-400 shrink-0" />
                  )}
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      void closeBrowserTab(tab.id);
                    }}
                    className="opacity-0 group-hover:opacity-100 p-0.5 rounded hover:bg-white/15 cursor-pointer shrink-0"
                    title="Close tab (Ctrl+W)"
                  >
                    <X className="w-3 h-3" />
                  </button>
                </div>
              );
            })}
            <button
              type="button"
              onClick={() => void createBrowserTab(NEWTAB_URL, "New Tab")}
              className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer shrink-0"
              style={{ color: "var(--text-secondary)" }}
              title="New Tab (Ctrl+T)"
            >
              <Plus className="w-3.5 h-3.5" />
            </button>
          </div>

          {/* 1-Click Switch to Vertical Arc Tabs */}
          <button
            type="button"
            onClick={() =>
              void updateBrowserSettings({ ...browserSettings, tab_layout: "sidebar" })
            }
            className="flex items-center gap-1 px-2 py-1 rounded-lg hover:bg-white/10 text-[10.5px] cursor-pointer shrink-0"
            style={{ color: "var(--text-muted)" }}
            title="Switch to Arc-style Vertical Sidebar Tabs"
          >
            <Columns className="w-3.5 h-3.5" />
            <span className="hidden xl:inline">Sidebar Tabs</span>
          </button>
        </div>
      )}

      {/* MAIN NAVIGATION & OMNIBOX CHROME BAR */}
      <div
        className={`flex items-center gap-1.5 px-2.5 border-b shrink-0 ${compact ? "py-1" : "py-1.5"}`}
        style={{
          backgroundColor: "var(--bg-surface)",
          borderColor: "var(--border-subtle)",
        }}
      >
        {/* Back / Forward / Reload / Home */}
        <div className="flex items-center gap-0.5 shrink-0">
          {browserSettings.tab_layout === "sidebar" && (
            <button
              type="button"
              onClick={() =>
                void updateBrowserSettings({ ...browserSettings, tab_layout: "top" })
              }
              className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
              style={{ color: "var(--text-muted)" }}
              title="Switch to Top Horizontal Tabs"
            >
              <LayoutPanelTop className="w-3.5 h-3.5" />
            </button>
          )}
          <button
            type="button"
            disabled={!activeTab || isNewTab}
            onClick={() => activeTab && void api.browserNavAction(activeTab.id, "back")}
            className="p-1.5 rounded-lg hover:bg-white/10 disabled:opacity-35 cursor-pointer"
            style={{ color: "var(--text-secondary)" }}
            title="Back"
          >
            <ArrowLeft className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            disabled={!activeTab || isNewTab}
            onClick={() => activeTab && void api.browserNavAction(activeTab.id, "forward")}
            className="p-1.5 rounded-lg hover:bg-white/10 disabled:opacity-35 cursor-pointer"
            style={{ color: "var(--text-secondary)" }}
            title="Forward"
          >
            <ArrowRight className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            disabled={!activeTab || isNewTab}
            onClick={() =>
              activeTab &&
              void api.browserNavAction(activeTab.id, activeTab.loading ? "stop" : "reload")
            }
            className="p-1.5 rounded-lg hover:bg-white/10 disabled:opacity-35 cursor-pointer"
            style={{ color: "var(--text-secondary)" }}
            title={activeTab?.loading ? "Stop loading" : "Reload"}
          >
            <RefreshCw className={`w-3.5 h-3.5 ${activeTab?.loading ? "animate-spin text-cyan-400" : ""}`} />
          </button>
          <button
            type="button"
            onClick={() => void handleNavigate(browserSettings.homepage_url || NEWTAB_URL)}
            className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
            style={{ color: "var(--text-secondary)" }}
            title="Startpage / Home"
          >
            <Home className="w-3.5 h-3.5" />
          </button>
        </div>

        {/* Omnibox URL & Search Input */}
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void handleNavigate(omnibox);
          }}
          className="flex-1 min-w-[160px] flex items-center gap-1.5 h-8 px-2.5 rounded-xl border transition-colors"
          style={{
            backgroundColor: "var(--bg-canvas)",
            borderColor: omniboxFocused ? "rgba(6, 182, 212, 0.55)" : "var(--border-subtle)",
          }}
        >
          {isNewTab ? (
            <Search className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
          ) : activeTab?.url.startsWith("https://") ? (
            <Lock className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
          ) : (
            <Globe className="w-3.5 h-3.5 opacity-60 shrink-0" />
          )}
          <input
            ref={omniboxRef}
            value={omnibox}
            onFocus={() => {
              setOmniboxFocused(true);
              if (!isNewTab && activeTab?.url) setOmnibox(activeTab.url);
            }}
            onBlur={() => {
              window.setTimeout(() => setOmniboxFocused(false), 160);
            }}
            onChange={(e) => setOmnibox(e.target.value)}
            placeholder={`Search ${browserSettings.search_engine} or enter any URL (Ctrl+L)...`}
            className="flex-1 min-w-0 bg-transparent text-[12px] font-mono outline-none"
            style={{ color: "var(--text-primary)" }}
          />
          {!isNewTab && activeTab && (
            <button
              type="button"
              onClick={() => void handleToggleBookmark()}
              className="p-1 rounded hover:bg-white/10 cursor-pointer shrink-0"
              style={{ color: matchingBookmark ? "#FBBF24" : "var(--text-muted)" }}
              title={matchingBookmark ? "Remove bookmark" : "Bookmark this page"}
            >
              <Star className={`w-3.5 h-3.5 ${matchingBookmark ? "fill-amber-400" : ""}`} />
            </button>
          )}
        </form>

        {/* Ad-Block Shield Pill */}
        <button
          type="button"
          onClick={() => setShieldBarOpen((v) => !v)}
          className="flex items-center gap-1 px-2.5 h-8 rounded-xl border text-[11px] font-semibold cursor-pointer transition-all shrink-0"
          style={{
            backgroundColor: shieldEffectiveOff
              ? "transparent"
              : browserSettings.adblock_level === "aggressive"
                ? "rgba(6, 182, 212, 0.16)"
                : "rgba(16, 185, 129, 0.15)",
            borderColor: shieldEffectiveOff
              ? "var(--border-subtle)"
              : browserSettings.adblock_level === "aggressive"
                ? "rgba(6, 182, 212, 0.45)"
                : "rgba(16, 185, 129, 0.45)",
            color: shieldEffectiveOff
              ? "var(--text-muted)"
              : browserSettings.adblock_level === "aggressive"
                ? "#22D3EE"
                : "#34D399",
          }}
          title="Native Rust Ad & Tracker Shield (click to inspect & configure)"
        >
          {shieldEffectiveOff ? (
            <ShieldOff className="w-3.5 h-3.5" />
          ) : browserSettings.adblock_level === "aggressive" ? (
            <ShieldAlert className="w-3.5 h-3.5" />
          ) : (
            <ShieldCheck className="w-3.5 h-3.5" />
          )}
          <span className="font-mono">
            {isNewTab ? adBlockStats?.total_blocked ?? 0 : activeTab?.blocked_count ?? 0}
          </span>
        </button>

        {/* Quick Tools: Zoom, Reader, Dark, Find, Mute, Snip, Scrape, Customize */}
        <div className="flex items-center gap-1 shrink-0">
          {!isNewTab && activeTab && (
            <>
              <div
                className="hidden 2xl:flex items-center rounded-lg border px-1 h-7"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                <button
                  type="button"
                  onClick={async () => {
                    await api.browserSetZoom(activeTab.id, Math.max(0.5, +(activeTab.zoom_level - 0.1).toFixed(2)));
                    await refreshBrowser();
                  }}
                  className="p-0.5 hover:bg-white/10 rounded cursor-pointer"
                  title="Zoom out"
                >
                  <ZoomOut className="w-3 h-3" />
                </button>
                <span className="font-mono text-[9.5px] px-1 opacity-75">
                  {Math.round((activeTab.zoom_level || 1) * 100)}%
                </span>
                <button
                  type="button"
                  onClick={async () => {
                    await api.browserSetZoom(activeTab.id, Math.min(2.0, +(activeTab.zoom_level + 0.1).toFixed(2)));
                    await refreshBrowser();
                  }}
                  className="p-0.5 hover:bg-white/10 rounded cursor-pointer"
                  title="Zoom in"
                >
                  <ZoomIn className="w-3 h-3" />
                </button>
              </div>

              <button
                type="button"
                onClick={async () => {
                  const on = await api.browserToggleReaderMode(activeTab.id);
                  await refreshBrowser();
                  pushToast(on ? "Reader Mode ON" : "Reader Mode OFF", "info");
                }}
                className="p-1.5 rounded-lg border hover:bg-white/10 cursor-pointer"
                style={{
                  borderColor: activeTab.reader_mode ? "rgba(6,182,212,0.5)" : "var(--border-subtle)",
                  color: activeTab.reader_mode ? "#22D3EE" : "var(--text-secondary)",
                }}
                title="Reader Mode (clean distraction-free typography)"
              >
                <BookOpen className="w-3.5 h-3.5" />
              </button>

              <button
                type="button"
                onClick={async () => {
                  const on = await api.browserToggleForceDark(activeTab.id);
                  await refreshBrowser();
                  pushToast(on ? "Force Dark Mode ON" : "Force Dark Mode OFF", "info");
                }}
                className="p-1.5 rounded-lg border hover:bg-white/10 cursor-pointer"
                style={{
                  borderColor: activeTab.force_dark ? "rgba(129,140,248,0.5)" : "var(--border-subtle)",
                  color: activeTab.force_dark ? "#A5B4FC" : "var(--text-secondary)",
                }}
                title="Toggle Force Dark Mode on this tab"
              >
                <Contrast className="w-3.5 h-3.5" />
              </button>

              <button
                type="button"
                onClick={() => setFindBarOpen((v) => !v)}
                className="p-1.5 rounded-lg border hover:bg-white/10 cursor-pointer"
                style={{
                  borderColor: findBarOpen ? "rgba(6,182,212,0.5)" : "var(--border-subtle)",
                  color: findBarOpen ? "#22D3EE" : "var(--text-secondary)",
                }}
                title="Find in Page (Ctrl+F)"
              >
                <Search className="w-3.5 h-3.5" />
              </button>

              <button
                type="button"
                onClick={async () => {
                  await api.browserSetMuted(activeTab.id, !activeTab.muted);
                  await refreshBrowser();
                }}
                className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
                style={{ color: activeTab.muted ? "#FB7185" : "var(--text-secondary)" }}
                title={activeTab.muted ? "Unmute tab" : "Mute tab"}
              >
                {activeTab.muted ? <VolumeX className="w-3.5 h-3.5" /> : <Volume2 className="w-3.5 h-3.5" />}
              </button>

              <button
                type="button"
                disabled={snipping || isSleeping}
                onClick={() => void handleQuickSnip()}
                className="flex items-center gap-1 px-2 h-8 rounded-xl border text-[10.5px] font-medium cursor-pointer hover:bg-amber-500/15 text-amber-300 disabled:opacity-40"
                style={{ borderColor: "rgba(245,158,11,0.35)" }}
                title="Capture live webpage screenshot directly into active Storyboard"
              >
                <Camera className="w-3.5 h-3.5" />
                <span className="hidden xl:inline">{snipping ? "Snipping..." : "Snip"}</span>
              </button>

              <button
                type="button"
                onClick={async () => {
                  try {
                    const src = await api.trendsTrackUrl(activeTab.url, activeTab.title || currentDomain);
                    await refreshTrends();
                    pushToast(`Added "${src.name}" to Autonomous Trends Radar!`, "success");
                  } catch (err) {
                    pushToast(`Could not track site: ${String(err)}`, "error");
                  }
                }}
                className="flex items-center gap-1 px-2 h-8 rounded-xl border text-[10.5px] font-medium cursor-pointer hover:bg-emerald-500/15 text-emerald-300"
                style={{ borderColor: "rgba(16,185,129,0.35)" }}
                title="Track this website automatically inside Autonomous Trends Radar"
              >
                <Sparkles className="w-3.5 h-3.5" />
                <span className="hidden 2xl:inline">Track Trend</span>
              </button>

              <button
                type="button"
                onClick={() => void api.browserNavAction(activeTab.id, "devtools")}
                className="hidden 2xl:inline-flex p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
                style={{ color: "var(--text-muted)" }}
                title="Open Chromium DevTools Inspector"
              >
                <Terminal className="w-3.5 h-3.5" />
              </button>
            </>
          )}

          {/* Flagship Scrape & Trends Button */}
          <button
            type="button"
            onClick={() => setSection("trends")}
            className="hidden xl:flex items-center gap-1.5 px-2.5 h-8 rounded-xl border text-[11px] font-semibold cursor-pointer hover:bg-cyan-500/15 text-cyan-300"
            style={{ borderColor: "rgba(6, 182, 212, 0.35)" }}
            title="Open Autonomous Trends Radar Dashboard (Y)"
          >
            <Zap className="w-3.5 h-3.5" />
            Trends Dashboard
          </button>

          <button
            type="button"
            onClick={() => void handleQuickScrape()}
            className="flex items-center gap-1.5 px-2.5 h-8 rounded-xl border text-[11px] font-semibold cursor-pointer transition-all"
            style={{
              backgroundColor: browserScraperOpen ? "rgba(6, 182, 212, 0.22)" : "rgba(6, 182, 212, 0.12)",
              borderColor: "rgba(6, 182, 212, 0.45)",
              color: "#22D3EE",
            }}
            title="Scrape live page for trends, tables, keywords, metrics & AI analysis"
          >
            <Radar className={`w-3.5 h-3.5 ${quickScraping ? "animate-spin" : ""}`} />
            <span className="hidden lg:inline">{quickScraping ? "Scraping..." : "Scrape & Trends"}</span>
          </button>

          {/* Customize Browser Button */}
          <button
            type="button"
            onClick={() => setBrowserCustomizeOpen(true)}
            className="p-1.5 rounded-xl border hover:bg-white/10 cursor-pointer"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
            title="Customize Pulse Browser (Layout, Shield, Search Engine, Custom CSS)"
          >
            <SlidersHorizontal className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      {/* INLINE OMNIBOX SUGGESTIONS STRIP (Above WebView2 dock — zero HWND overlap!) */}
      {omniboxSuggestions.length > 0 && (
        <div
          className="px-3 py-1.5 border-b flex items-center gap-1.5 overflow-x-auto shrink-0"
          style={{ backgroundColor: "var(--bg-elevated)", borderColor: "var(--border-subtle)" }}
        >
          <span className="text-[9.5px] uppercase tracking-wider shrink-0" style={{ color: "var(--text-muted)" }}>
            Jump to:
          </span>
          {omniboxSuggestions.map((s) => (
            <button
              key={s.url}
              type="button"
              onMouseDown={(e) => {
                e.preventDefault();
                void handleNavigate(s.url);
              }}
              className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg border text-[11px] hover:border-cyan-500/45 cursor-pointer shrink-0 max-w-[240px]"
              style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
            >
              {s.kind === "bookmark" ? (
                <Star className="w-3 h-3 text-amber-400 shrink-0" />
              ) : (
                <Globe className="w-3 h-3 opacity-60 shrink-0" />
              )}
              <span className="truncate">{s.title}</span>
            </button>
          ))}
        </div>
      )}

      {/* INLINE BOOKMARKS BAR */}
      {browserSettings.show_bookmarks_bar && browserBookmarks.length > 0 && (
        <div
          className="px-2.5 py-1 border-b flex items-center gap-1 overflow-x-auto shrink-0 no-scrollbar"
          style={{ backgroundColor: "var(--bg-shell)", borderColor: "var(--border-subtle)" }}
        >
          {browserBookmarks.slice(0, 14).map((bm) => (
            <button
              key={bm.id}
              type="button"
              onClick={() => void handleNavigate(bm.url)}
              onAuxClick={(e) => {
                if (e.button === 1) {
                  e.preventDefault();
                  void createBrowserTab(bm.url, bm.title);
                }
              }}
              className="flex items-center gap-1.5 px-2 py-0.5 rounded-md hover:bg-white/10 text-[11px] cursor-pointer shrink-0 max-w-[165px]"
              style={{ color: "var(--text-secondary)" }}
              title={`${bm.title} (${bm.url}) · Middle-click for new tab`}
            >
              <span className="w-2 h-2 rounded-full shrink-0" style={{ backgroundColor: bm.favicon_color || "#06B6D4" }} />
              <span className="truncate">{bm.title}</span>
            </button>
          ))}
        </div>
      )}

      {/* INLINE AD-BLOCK SHIELD QUICK INSPECTOR BAR (Shifts WebView2 cleanly, zero flicker!) */}
      {shieldBarOpen && (
        <div
          className="px-3.5 py-2 border-b flex flex-wrap items-center justify-between gap-2 shrink-0"
          style={{
            backgroundColor: "rgba(16, 185, 129, 0.07)",
            borderColor: "rgba(16, 185, 129, 0.25)",
          }}
        >
          <div className="flex items-center gap-2.5 flex-wrap">
            <span className="flex items-center gap-1.5 text-[11.5px] font-semibold text-emerald-400">
              <Shield className="w-3.5 h-3.5" />
              Rust Network Shield
            </span>
            <div className="flex items-center rounded-lg border p-0.5" style={{ borderColor: "var(--border-subtle)", backgroundColor: "var(--bg-canvas)" }}>
              {(["off", "standard", "aggressive"] as const).map((lvl) => {
                const act = browserSettings.adblock_level === lvl;
                return (
                  <button
                    key={lvl}
                    type="button"
                    onClick={() => void updateBrowserSettings({ ...browserSettings, adblock_level: lvl })}
                    className="px-2 py-0.5 rounded-md text-[10.5px] font-medium capitalize cursor-pointer transition-colors"
                    style={{
                      backgroundColor: act ? "rgba(16,185,129,0.22)" : "transparent",
                      color: act ? "#34D399" : "var(--text-muted)",
                    }}
                  >
                    {lvl}
                  </button>
                );
              })}
            </div>
            {currentDomain && (
              <button
                type="button"
                onClick={() => void handleToggleDomainAllowlist()}
                className="px-2.5 py-1 rounded-lg border text-[10.5px] font-medium cursor-pointer hover:bg-white/5"
                style={{
                  borderColor: isDomainAllowlisted ? "rgba(245,158,11,0.45)" : "var(--border-subtle)",
                  color: isDomainAllowlisted ? "#FBBF24" : "var(--text-secondary)",
                }}
              >
                {isDomainAllowlisted ? `Resume Shield on ${currentDomain}` : `Pause on ${currentDomain}`}
              </button>
            )}
          </div>
          <div className="flex items-center gap-2 text-[10.5px] font-mono">
            {activeTab && activeTab.blocked_hosts.length > 0 && (
              <span className="hidden xl:inline text-[10px] opacity-80 truncate max-w-[320px]">
                Blocked: {activeTab.blocked_hosts.slice(0, 3).join(", ")}
              </span>
            )}
            {adBlockStats && (
              <span className="text-emerald-400">
                {adBlockStats.total_blocked.toLocaleString()} total · ~{adBlockStats.est_mb_saved} MB saved
              </span>
            )}
            <button
              type="button"
              onClick={() => setShieldBarOpen(false)}
              className="p-0.5 rounded hover:bg-white/10 cursor-pointer"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>
      )}

      {/* INLINE FIND-IN-PAGE BAR */}
      {findBarOpen && activeTab && !isNewTab && (
        <div
          className="px-3.5 py-1.5 border-b flex items-center gap-2 shrink-0"
          style={{ backgroundColor: "var(--bg-elevated)", borderColor: "var(--border-subtle)" }}
        >
          <Search className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
          <input
            autoFocus
            value={findQuery}
            onChange={(e) => {
              setFindQuery(e.target.value);
              if (e.target.value.trim()) {
                void api.browserFindInPage(activeTab.id, e.target.value);
              }
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter" && findQuery.trim()) {
                void api.browserFindInPage(activeTab.id, findQuery);
              } else if (e.key === "Escape") {
                setFindBarOpen(false);
              }
            }}
            placeholder="Find in page (press Enter for next match)..."
            className="flex-1 max-w-sm h-7 px-2.5 rounded-lg border text-[11.5px] outline-none"
            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
          />
          <button
            type="button"
            onClick={() => findQuery.trim() && void api.browserFindInPage(activeTab.id, findQuery)}
            className="px-2.5 py-1 rounded-lg border text-[11px] cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            Next
          </button>
          <button
            type="button"
            onClick={() => setFindBarOpen(false)}
            className="p-1 rounded hover:bg-white/10 cursor-pointer ml-auto"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      )}

      {/* MAIN CONTENT STAGE + OPTIONAL SIDE-BY-SIDE SCRAPE INTELLIGENCE DRAWER */}
      <div className="flex-1 min-h-0 flex overflow-hidden">
        {/* Native WebView2 Dock / Zero-RAM Startpage / Sleeping Placeholder */}
        <div ref={dockRef} className="flex-1 min-w-0 h-full relative overflow-hidden">
          {isNewTab ? (
            /* ZERO-RAM INSTANT STARTPAGE (pulse://newtab) */
            <div className="h-full w-full overflow-y-auto px-6 py-8 flex flex-col items-center">
              <div className="w-full max-w-4xl space-y-7">
                {/* Hero Header */}
                <div className="text-center space-y-2">
                  <div className="inline-flex items-center gap-2 px-3 py-1 rounded-full border text-[11px] font-medium"
                    style={{
                      backgroundColor: "rgba(6, 182, 212, 0.1)",
                      borderColor: "rgba(6, 182, 212, 0.3)",
                      color: "#22D3EE",
                    }}
                  >
                    <ShieldCheck className="w-3.5 h-3.5" />
                    Native Rust WebView2 · Compiled Ad-Block · Live Trend Scraper
                  </div>
                  <h1 className="text-2xl font-bold tracking-tight">Pulse Browser</h1>
                  <p className="text-[12.5px]" style={{ color: "var(--text-muted)" }}>
                    Zero-lag research, distraction-free browsing & 1-click trend intelligence synced directly into Pulse AI, Storyboards & Automations.
                  </p>
                </div>

                {/* Centered Search Box + Engine Pills */}
                <div className="space-y-2.5 max-w-2xl mx-auto">
                  <form
                    onSubmit={(e) => {
                      e.preventDefault();
                      void handleNavigate(newTabSearch);
                      setNewTabSearch("");
                    }}
                    className="flex items-center gap-2 h-12 px-4 rounded-2xl border shadow-lg transition-all focus-within:border-cyan-400/60"
                    style={{
                      backgroundColor: "var(--bg-surface)",
                      borderColor: "var(--border-strong)",
                    }}
                  >
                    <Search className="w-4 h-4 text-cyan-400 shrink-0" />
                    <input
                      value={newTabSearch}
                      onChange={(e) => setNewTabSearch(e.target.value)}
                      placeholder={`Search with ${browserSettings.search_engine} or paste any URL to browse & scrape...`}
                      className="flex-1 bg-transparent text-[13.5px] outline-none"
                      style={{ color: "var(--text-primary)" }}
                    />
                    <button
                      type="submit"
                      className="px-3.5 py-1.5 rounded-xl text-[12px] font-semibold cursor-pointer"
                      style={{ backgroundColor: "#06B6D4", color: "#041318" }}
                    >
                      Go
                    </button>
                  </form>
                  <div className="flex items-center justify-center flex-wrap gap-1.5">
                    {QUICK_SEARCH_ENGINES.map((eng) => {
                      const act = browserSettings.search_engine === eng.id;
                      return (
                        <button
                          key={eng.id}
                          type="button"
                          onClick={() =>
                            void updateBrowserSettings({ ...browserSettings, search_engine: eng.id })
                          }
                          className="px-2.5 py-1 rounded-lg border text-[11px] font-medium cursor-pointer transition-colors"
                          style={{
                            backgroundColor: act ? "rgba(6, 182, 212, 0.16)" : "var(--bg-surface)",
                            borderColor: act ? "rgba(6, 182, 212, 0.45)" : "var(--border-subtle)",
                            color: act ? "#22D3EE" : "var(--text-secondary)",
                          }}
                        >
                          {eng.label}
                        </button>
                      );
                    })}
                  </div>
                </div>

                {/* Live Shield Privacy Metrics */}
                <div className="grid grid-cols-2 md:grid-cols-4 gap-3">
                  {[
                    {
                      label: "Ads & Trackers Blocked",
                      val: (adBlockStats?.total_blocked ?? 0).toLocaleString(),
                      color: "#34D399",
                    },
                    {
                      label: "Compiled Shield Rules",
                      val: (adBlockStats?.rules_count ?? 260).toLocaleString(),
                      color: "#22D3EE",
                    },
                    {
                      label: "Est. Bandwidth Saved",
                      val: `${adBlockStats?.est_mb_saved ?? 0} MB`,
                      color: "#A5B4FC",
                    },
                    {
                      label: "Trend Snapshots Saved",
                      val: scrapeSnapshots.length.toLocaleString(),
                      color: "#FBBF24",
                    },
                  ].map((m) => (
                    <div
                      key={m.label}
                      className="p-3.5 rounded-2xl border"
                      style={{
                        backgroundColor: "var(--bg-surface)",
                        borderColor: "var(--border-subtle)",
                      }}
                    >
                      <div className="text-xl font-bold font-mono" style={{ color: m.color }}>
                        {m.val}
                      </div>
                      <div className="text-[11px] mt-0.5" style={{ color: "var(--text-muted)" }}>
                        {m.label}
                      </div>
                    </div>
                  ))}
                </div>

                {/* Speed Dial Bookmarks */}
                <div className="space-y-2.5">
                  <div className="flex items-center justify-between">
                    <span className="text-[11.5px] font-semibold uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
                      Research & Trend Speed Dial
                    </span>
                    <button
                      type="button"
                      onClick={() => setAddingDial((v) => !v)}
                      className="flex items-center gap-1 px-2.5 py-1 rounded-lg border text-[11px] cursor-pointer hover:bg-white/5"
                      style={{ borderColor: "var(--border-subtle)", color: "#22D3EE" }}
                    >
                      <Plus className="w-3 h-3" />
                      Add Shortcut
                    </button>
                  </div>

                  {addingDial && (
                    <form
                      onSubmit={(e) => void handleAddSpeedDial(e)}
                      className="p-3 rounded-xl border flex flex-wrap items-center gap-2"
                      style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                    >
                      <input
                        value={dialTitle}
                        onChange={(e) => setDialTitle(e.target.value)}
                        placeholder="Title (e.g. Product Hunt)"
                        className="h-8 px-2.5 rounded-lg border text-[11.5px] outline-none flex-1 min-w-[140px]"
                        style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                      />
                      <input
                        value={dialUrl}
                        onChange={(e) => setDialUrl(e.target.value)}
                        placeholder="https://www.producthunt.com"
                        className="h-8 px-2.5 rounded-lg border text-[11.5px] font-mono outline-none flex-[2] min-w-[200px]"
                        style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                      />
                      <button
                        type="submit"
                        className="h-8 px-3.5 rounded-lg text-[11.5px] font-semibold cursor-pointer"
                        style={{ backgroundColor: "#06B6D4", color: "#041318" }}
                      >
                        Pin
                      </button>
                    </form>
                  )}

                  <div className="grid grid-cols-2 sm:grid-cols-4 gap-2.5">
                    {speedDialBookmarks.map((bm) => (
                      <div
                        key={bm.id}
                        onClick={() => void handleNavigate(bm.url)}
                        className="group relative p-3 rounded-2xl border cursor-pointer transition-all hover:border-cyan-500/45 flex items-center gap-2.5"
                        style={{
                          backgroundColor: "var(--bg-surface)",
                          borderColor: "var(--border-subtle)",
                        }}
                      >
                        <div
                          className="w-8 h-8 rounded-xl flex items-center justify-center text-[12px] font-bold text-white shrink-0"
                          style={{ backgroundColor: bm.favicon_color || "#06B6D4" }}
                        >
                          {bm.title.slice(0, 2).toUpperCase()}
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="text-[12px] font-semibold truncate">{bm.title}</div>
                          <div className="text-[10px] font-mono truncate" style={{ color: "var(--text-muted)" }}>
                            {extractDomain(bm.url)}
                          </div>
                        </div>
                        <button
                          type="button"
                          onClick={async (e) => {
                            e.stopPropagation();
                            await api.browserDeleteBookmark(bm.id);
                            await refreshBrowser();
                          }}
                          className="opacity-0 group-hover:opacity-100 absolute top-1.5 right-1.5 p-1 rounded-md hover:bg-rose-500/20 hover:text-rose-400 cursor-pointer"
                          style={{ color: "var(--text-muted)" }}
                          title="Remove shortcut"
                        >
                          <Trash2 className="w-3 h-3" />
                        </button>
                      </div>
                    ))}
                  </div>
                </div>

                {/* Recent Trend Scrapes */}
                {scrapeSnapshots.length > 0 && (
                  <div className="space-y-2.5">
                    <div className="flex items-center justify-between">
                      <span className="text-[11.5px] font-semibold uppercase tracking-wider flex items-center gap-1.5" style={{ color: "var(--text-muted)" }}>
                        <Sparkles className="w-3.5 h-3.5 text-cyan-400" />
                        Recent Trend Intelligence Scrapes
                      </span>
                      <button
                        type="button"
                        onClick={() => setBrowserScraperOpen(true)}
                        className="text-[11px] text-cyan-400 hover:underline cursor-pointer"
                      >
                        Open Scraper Drawer →
                      </button>
                    </div>
                    <div className="grid grid-cols-1 md:grid-cols-2 gap-2.5">
                      {scrapeSnapshots.slice(0, 4).map((snap) => (
                        <div
                          key={snap.id}
                          onClick={() => {
                            setActiveScrapeSnapshotId(snap.id);
                            setBrowserScraperOpen(true);
                          }}
                          className="p-3 rounded-2xl border cursor-pointer hover:border-cyan-500/45 transition-colors space-y-1.5"
                          style={{
                            backgroundColor: "var(--bg-surface)",
                            borderColor: "var(--border-subtle)",
                          }}
                        >
                          <div className="flex items-start justify-between gap-2">
                            <div className="text-[12px] font-semibold truncate">{snap.title}</div>
                            <span className="text-[10px] font-mono text-cyan-400 shrink-0">
                              {snap.items_count} items
                            </span>
                          </div>
                          <div className="flex items-center justify-between text-[10.5px]" style={{ color: "var(--text-muted)" }}>
                            <span className="font-mono truncate">{snap.domain}</span>
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                void handleNavigate(snap.url);
                              }}
                              className="inline-flex items-center gap-1 text-cyan-400 hover:underline cursor-pointer shrink-0"
                            >
                              Visit <ExternalLink className="w-2.5 h-2.5" />
                            </button>
                          </div>
                        </div>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            </div>
          ) : isSleeping && activeTab ? (
            /* HIBERNATED TAB PLACEHOLDER */
            <div className="h-full w-full flex flex-col items-center justify-center gap-4 p-6 text-center">
              <div className="w-12 h-12 rounded-2xl bg-cyan-500/12 text-cyan-400 flex items-center justify-center">
                <MoonStar className="w-6 h-6" />
              </div>
              <div className="space-y-1">
                <div className="text-[15px] font-semibold">{activeTab.title} is Hibernating</div>
                <p className="text-[12px] max-w-md" style={{ color: "var(--text-muted)" }}>
                  RAM was reclaimed while idle. Click below to wake the native WebView2 tab right where you left off.
                </p>
              </div>
              <button
                type="button"
                onClick={async () => {
                  const bounds = measureBounds();
                  if (bounds) {
                    await api.browserActivateTab(activeTab.id, bounds);
                    await refreshBrowser();
                  }
                }}
                className="flex items-center gap-2 px-4 py-2 rounded-xl text-[12px] font-semibold cursor-pointer"
                style={{ backgroundColor: "#06B6D4", color: "#041318" }}
              >
                <Zap className="w-3.5 h-3.5" />
                Wake Tab Instantly
              </button>
            </div>
          ) : (
            /* NATIVE WEBVIEW2 SURFACE HOST (Rust WebView2 docks pixel-perfectly over this rect) */
            <div className="h-full w-full flex items-center justify-center text-xs font-mono" style={{ color: "var(--text-muted)" }}>
              Loading native Rust WebView2...
            </div>
          )}
        </div>

        {/* Dockable Right-Side Scrape & Trend Intelligence Drawer */}
        {browserScraperOpen && (
          <ScrapeIntelligenceDrawer
            activeTab={activeTab}
            onClose={() => setBrowserScraperOpen(false)}
            onOpenUrl={(url) => void handleNavigate(url)}
          />
        )}
      </div>
    </div>
  );
};
