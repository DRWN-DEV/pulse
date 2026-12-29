import React, { useEffect, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  Code2,
  Columns,
  Globe,
  LayoutPanelTop,
  Moon,
  Plus,
  Search,
  Shield,
  ShieldAlert,
  ShieldOff,
  SlidersHorizontal,
  Trash2,
  X,
} from "lucide-react";
import { backdropVariants, modalVariants } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type { BrowserSettings } from "../../types";

const SEARCH_ENGINES = [
  { id: "google", label: "Google", hint: "Fast general search" },
  { id: "duckduckgo", label: "DuckDuckGo", hint: "Privacy-first" },
  { id: "brave", label: "Brave Search", hint: "Independent index" },
  { id: "perplexity", label: "Perplexity", hint: "AI answer engine" },
  { id: "bing", label: "Bing", hint: "Microsoft web search" },
  { id: "youtube", label: "YouTube", hint: "Video & creator trends" },
  { id: "github", label: "GitHub", hint: "Repos & OSS trends" },
  { id: "reddit", label: "Reddit", hint: "Community discussions" },
  { id: "custom", label: "Custom (%s)", hint: "Your own URL template" },
];

export const BrowserCustomizeModal: React.FC = () => {
  const {
    browserCustomizeOpen,
    setBrowserCustomizeOpen,
    browserSettings,
    updateBrowserSettings,
    adBlockStats,
    refreshBrowser,
    pushToast,
  } = usePulse();

  const [draft, setDraft] = useState<BrowserSettings>(browserSettings);
  const [newAllowDomain, setNewAllowDomain] = useState("");
  const [newBlockDomain, setNewBlockDomain] = useState("");
  const [cssDomain, setCssDomain] = useState("");
  const [cssCode, setCssCode] = useState("");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (browserCustomizeOpen) {
      setDraft(browserSettings);
      const firstDomain = Object.keys(browserSettings.custom_css_by_domain || {})[0] || "";
      setCssDomain(firstDomain);
      setCssCode(firstDomain ? browserSettings.custom_css_by_domain[firstDomain] || "" : "");
    }
  }, [browserCustomizeOpen, browserSettings]);

  const handleSave = async () => {
    setSaving(true);
    try {
      await updateBrowserSettings(draft);
      pushToast("Pulse Browser customization saved & applied live!", "success");
      setBrowserCustomizeOpen(false);
    } finally {
      setSaving(false);
    }
  };

  const addDomainToList = (field: "allowlisted_domains" | "custom_block_domains", raw: string) => {
    const clean = raw
      .trim()
      .toLowerCase()
      .replace(/^https?:\/\//, "")
      .split("/")[0];
    if (!clean) return;
    if (draft[field].includes(clean)) return;
    setDraft((prev) => ({ ...prev, [field]: [...prev[field], clean] }));
  };

  const saveDomainCss = () => {
    const clean = cssDomain
      .trim()
      .toLowerCase()
      .replace(/^https?:\/\//, "")
      .split("/")[0];
    if (!clean) return;
    setDraft((prev) => {
      const nextMap = { ...(prev.custom_css_by_domain || {}) };
      if (!cssCode.trim()) {
        delete nextMap[clean];
      } else {
        nextMap[clean] = cssCode;
      }
      return { ...prev, custom_css_by_domain: nextMap };
    });
    pushToast(`Updated custom CSS rule for ${clean} (click Save to apply)`, "info");
  };

  return (
    <AnimatePresence>
      {browserCustomizeOpen && (
        <motion.div
          variants={backdropVariants}
          initial="initial"
          animate="animate"
          exit="exit"
          className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/65 backdrop-blur-sm"
          onClick={() => setBrowserCustomizeOpen(false)}
        >
          <motion.div
            variants={modalVariants}
            initial="initial"
            animate="animate"
            exit="exit"
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-2xl max-h-[86vh] rounded-2xl border shadow-2xl flex flex-col overflow-hidden"
            style={{
              backgroundColor: "var(--bg-surface)",
              borderColor: "var(--border-strong)",
            }}
          >
            {/* Header */}
            <div
              className="px-5 py-3.5 border-b flex items-center justify-between"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <div className="flex items-center gap-2.5">
                <div className="w-8 h-8 rounded-xl bg-cyan-500/15 text-cyan-400 flex items-center justify-center">
                  <SlidersHorizontal className="w-4 h-4" />
                </div>
                <div>
                  <h2 className="text-[14px] font-semibold">Customize Pulse Browser</h2>
                  <p className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                    Tab architecture, native Rust Ad-Block Shield, search engine, RAM hibernation & per-site CSS
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => setBrowserCustomizeOpen(false)}
                className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
                style={{ color: "var(--text-muted)" }}
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            {/* Body */}
            <div className="flex-1 overflow-y-auto p-5 space-y-5">
              {/* 1. Tab Layout & Chrome */}
              <section className="space-y-2.5">
                <div className="text-[11px] font-semibold uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
                  Tab Layout & Appearance
                </div>
                <div className="grid grid-cols-2 gap-2.5">
                  {[
                    {
                      id: "top",
                      title: "Top Horizontal Tabs",
                      desc: "Classic ultra-sleek strip above the omnibox",
                      icon: <LayoutPanelTop className="w-4 h-4" />,
                    },
                    {
                      id: "sidebar",
                      title: "Vertical Sidebar Tabs (Arc Style)",
                      desc: "Full tab list in Left Rail for max vertical canvas",
                      icon: <Columns className="w-4 h-4" />,
                    },
                  ].map((opt) => {
                    const active = draft.tab_layout === opt.id;
                    return (
                      <button
                        key={opt.id}
                        type="button"
                        onClick={() => setDraft((p) => ({ ...p, tab_layout: opt.id }))}
                        className="p-3 rounded-xl border text-left cursor-pointer transition-all flex items-start gap-2.5"
                        style={{
                          backgroundColor: active ? "rgba(6, 182, 212, 0.12)" : "var(--bg-canvas)",
                          borderColor: active ? "rgba(6, 182, 212, 0.5)" : "var(--border-subtle)",
                        }}
                      >
                        <span className={active ? "text-cyan-400 mt-0.5" : "opacity-60 mt-0.5"}>{opt.icon}</span>
                        <div>
                          <div className="text-[12px] font-semibold">{opt.title}</div>
                          <div className="text-[10.5px]" style={{ color: "var(--text-muted)" }}>
                            {opt.desc}
                          </div>
                        </div>
                      </button>
                    );
                  })}
                </div>

                <div className="grid grid-cols-3 gap-2 pt-1">
                  {[
                    {
                      key: "show_bookmarks_bar" as const,
                      label: "Bookmarks Bar",
                      desc: "Quick-launch bar",
                    },
                    {
                      key: "compact_chrome" as const,
                      label: "Compact Chrome",
                      desc: "Tighter toolbar height",
                    },
                    {
                      key: "force_dark" as const,
                      label: "Default Force Dark",
                      desc: "Invert bright sites",
                    },
                  ].map((toggle) => {
                    const on = Boolean(draft[toggle.key]);
                    return (
                      <button
                        key={toggle.key}
                        type="button"
                        onClick={() => setDraft((p) => ({ ...p, [toggle.key]: !p[toggle.key] }))}
                        className="p-2.5 rounded-xl border text-left cursor-pointer transition-colors"
                        style={{
                          backgroundColor: on ? "rgba(99, 102, 241, 0.12)" : "var(--bg-canvas)",
                          borderColor: on ? "rgba(99, 102, 241, 0.45)" : "var(--border-subtle)",
                        }}
                      >
                        <div className="flex items-center justify-between">
                          <span className="text-[11.5px] font-semibold">{toggle.label}</span>
                          <span
                            className="w-2 h-2 rounded-full"
                            style={{ backgroundColor: on ? "#34D399" : "var(--border-strong)" }}
                          />
                        </div>
                        <div className="text-[10px] mt-0.5" style={{ color: "var(--text-muted)" }}>
                          {toggle.desc}
                        </div>
                      </button>
                    );
                  })}
                </div>
              </section>

              {/* 2. Native Rust Ad-Block & Privacy Shield */}
              <section className="space-y-2.5">
                <div className="flex items-center justify-between">
                  <span className="text-[11px] font-semibold uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
                    Native Rust Ad & Tracker Shield
                  </span>
                  {adBlockStats && (
                    <span className="text-[10.5px] font-mono text-emerald-400">
                      {adBlockStats.total_blocked.toLocaleString()} blocked · {adBlockStats.rules_count} rules · ~{adBlockStats.est_mb_saved} MB saved
                    </span>
                  )}
                </div>
                <div className="grid grid-cols-3 gap-2">
                  {[
                    {
                      id: "off",
                      label: "Off",
                      desc: "No filtering",
                      icon: <ShieldOff className="w-4 h-4" />,
                      accent: "#94A3B8",
                    },
                    {
                      id: "standard",
                      label: "Standard",
                      desc: "Ads, popunders & banners",
                      icon: <Shield className="w-4 h-4" />,
                      accent: "#10B981",
                    },
                    {
                      id: "aggressive",
                      label: "Aggressive",
                      desc: "Strict trackers + telemetry",
                      icon: <ShieldAlert className="w-4 h-4" />,
                      accent: "#06B6D4",
                    },
                  ].map((lvl) => {
                    const active = draft.adblock_level === lvl.id;
                    return (
                      <button
                        key={lvl.id}
                        type="button"
                        onClick={() => setDraft((p) => ({ ...p, adblock_level: lvl.id }))}
                        className="p-2.5 rounded-xl border text-left cursor-pointer transition-all"
                        style={{
                          backgroundColor: active ? `${lvl.accent}1A` : "var(--bg-canvas)",
                          borderColor: active ? `${lvl.accent}88` : "var(--border-subtle)",
                        }}
                      >
                        <div className="flex items-center gap-1.5" style={{ color: active ? lvl.accent : "var(--text-primary)" }}>
                          {lvl.icon}
                          <span className="text-[12px] font-semibold">{lvl.label}</span>
                        </div>
                        <div className="text-[10px] mt-1" style={{ color: "var(--text-muted)" }}>
                          {lvl.desc}
                        </div>
                      </button>
                    );
                  })}
                </div>

                {/* Allowlist & Custom Blocklist */}
                <div className="grid grid-cols-2 gap-3 pt-1">
                  <div className="p-3 rounded-xl border space-y-2" style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}>
                    <div className="text-[11px] font-semibold">Allowlisted Sites (Shield Paused)</div>
                    <div className="flex gap-1.5">
                      <input
                        value={newAllowDomain}
                        onChange={(e) => setNewAllowDomain(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") {
                            e.preventDefault();
                            addDomainToList("allowlisted_domains", newAllowDomain);
                            setNewAllowDomain("");
                          }
                        }}
                        placeholder="example.com"
                        className="flex-1 min-w-0 h-7 px-2 rounded-lg border text-[11px] font-mono outline-none"
                        style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                      />
                      <button
                        type="button"
                        onClick={() => {
                          addDomainToList("allowlisted_domains", newAllowDomain);
                          setNewAllowDomain("");
                        }}
                        className="h-7 px-2 rounded-lg border hover:bg-white/5 cursor-pointer"
                        style={{ borderColor: "var(--border-subtle)" }}
                      >
                        <Plus className="w-3.5 h-3.5" />
                      </button>
                    </div>
                    <div className="flex flex-wrap gap-1">
                      {draft.allowlisted_domains.length === 0 ? (
                        <span className="text-[10px]" style={{ color: "var(--text-muted)" }}>
                          No allowlisted domains
                        </span>
                      ) : (
                        draft.allowlisted_domains.map((d) => (
                          <span
                            key={d}
                            className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md text-[10px] font-mono bg-emerald-500/15 text-emerald-300"
                          >
                            {d}
                            <button
                              type="button"
                              onClick={() =>
                                setDraft((p) => ({
                                  ...p,
                                  allowlisted_domains: p.allowlisted_domains.filter((x) => x !== d),
                                }))
                              }
                              className="cursor-pointer hover:text-white"
                            >
                              <X className="w-2.5 h-2.5" />
                            </button>
                          </span>
                        ))
                      )}
                    </div>
                  </div>

                  <div className="p-3 rounded-xl border space-y-2" style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}>
                    <div className="text-[11px] font-semibold">Custom Blocked Domains</div>
                    <div className="flex gap-1.5">
                      <input
                        value={newBlockDomain}
                        onChange={(e) => setNewBlockDomain(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") {
                            e.preventDefault();
                            addDomainToList("custom_block_domains", newBlockDomain);
                            setNewBlockDomain("");
                          }
                        }}
                        placeholder="tracker.site.com"
                        className="flex-1 min-w-0 h-7 px-2 rounded-lg border text-[11px] font-mono outline-none"
                        style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                      />
                      <button
                        type="button"
                        onClick={() => {
                          addDomainToList("custom_block_domains", newBlockDomain);
                          setNewBlockDomain("");
                        }}
                        className="h-7 px-2 rounded-lg border hover:bg-white/5 cursor-pointer"
                        style={{ borderColor: "var(--border-subtle)" }}
                      >
                        <Plus className="w-3.5 h-3.5" />
                      </button>
                    </div>
                    <div className="flex flex-wrap gap-1">
                      {draft.custom_block_domains.length === 0 ? (
                        <span className="text-[10px]" style={{ color: "var(--text-muted)" }}>
                          No custom block domains
                        </span>
                      ) : (
                        draft.custom_block_domains.map((d) => (
                          <span
                            key={d}
                            className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md text-[10px] font-mono bg-rose-500/15 text-rose-300"
                          >
                            {d}
                            <button
                              type="button"
                              onClick={() =>
                                setDraft((p) => ({
                                  ...p,
                                  custom_block_domains: p.custom_block_domains.filter((x) => x !== d),
                                }))
                              }
                              className="cursor-pointer hover:text-white"
                            >
                              <X className="w-2.5 h-2.5" />
                            </button>
                          </span>
                        ))
                      )}
                    </div>
                  </div>
                </div>
              </section>

              {/* 3. Search Engine & RAM Hibernation */}
              <section className="space-y-2.5">
                <div className="text-[11px] font-semibold uppercase tracking-wider flex items-center gap-1.5" style={{ color: "var(--text-muted)" }}>
                  <Search className="w-3.5 h-3.5" />
                  Default Search Engine & Performance
                </div>
                <div className="grid grid-cols-3 gap-1.5">
                  {SEARCH_ENGINES.map((se) => {
                    const active = draft.search_engine === se.id;
                    return (
                      <button
                        key={se.id}
                        type="button"
                        onClick={() => setDraft((p) => ({ ...p, search_engine: se.id }))}
                        className="px-2.5 py-2 rounded-xl border text-left cursor-pointer transition-colors"
                        style={{
                          backgroundColor: active ? "rgba(6,182,212,0.14)" : "var(--bg-canvas)",
                          borderColor: active ? "rgba(6,182,212,0.45)" : "var(--border-subtle)",
                        }}
                      >
                        <div className="text-[11.5px] font-semibold">{se.label}</div>
                        <div className="text-[9.5px]" style={{ color: "var(--text-muted)" }}>
                          {se.hint}
                        </div>
                      </button>
                    );
                  })}
                </div>
                {draft.search_engine === "custom" && (
                  <input
                    value={draft.custom_search_url}
                    onChange={(e) => setDraft((p) => ({ ...p, custom_search_url: e.target.value }))}
                    placeholder="https://search.example.com/?q=%s"
                    className="w-full h-8 px-3 rounded-xl border text-[11.5px] font-mono outline-none"
                    style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                  />
                )}

                <div className="grid grid-cols-2 gap-3 pt-1">
                  <div className="space-y-1">
                    <label className="text-[11px] font-medium flex items-center gap-1">
                      <Moon className="w-3 h-3 text-cyan-400" />
                      Idle Tab RAM Hibernation
                    </label>
                    <select
                      value={draft.auto_sleep_mins}
                      onChange={(e) => setDraft((p) => ({ ...p, auto_sleep_mins: Number(e.target.value) }))}
                      className="w-full h-8 px-2.5 rounded-xl border text-[11.5px] outline-none"
                      style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                    >
                      <option value={0}>Keep Alive (Never sleep)</option>
                      <option value={5}>After 5 minutes</option>
                      <option value={15}>After 15 minutes</option>
                      <option value={20}>After 20 minutes (Recommended)</option>
                      <option value={45}>After 45 minutes</option>
                      <option value={60}>After 60 minutes</option>
                    </select>
                  </div>
                  <div className="space-y-1">
                    <label className="text-[11px] font-medium flex items-center gap-1">
                      <Globe className="w-3 h-3 text-cyan-400" />
                      Homepage URL
                    </label>
                    <input
                      value={draft.homepage_url}
                      onChange={(e) => setDraft((p) => ({ ...p, homepage_url: e.target.value }))}
                      placeholder="pulse://newtab"
                      className="w-full h-8 px-2.5 rounded-xl border text-[11.5px] font-mono outline-none"
                      style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                    />
                  </div>
                </div>
              </section>

              {/* 4. Per-Domain Custom CSS Injector */}
              <section className="space-y-2">
                <div className="text-[11px] font-semibold uppercase tracking-wider flex items-center gap-1.5" style={{ color: "var(--text-muted)" }}>
                  <Code2 className="w-3.5 h-3.5" />
                  Per-Domain Custom CSS Injector
                </div>
                <div className="p-3 rounded-xl border space-y-2" style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}>
                  {Object.keys(draft.custom_css_by_domain || {}).length > 0 && (
                    <div className="flex flex-wrap gap-1.5">
                      {Object.keys(draft.custom_css_by_domain).map((dom) => (
                        <button
                          key={dom}
                          type="button"
                          onClick={() => {
                            setCssDomain(dom);
                            setCssCode(draft.custom_css_by_domain[dom] || "");
                          }}
                          className="px-2 py-0.5 rounded-md border text-[10.5px] font-mono cursor-pointer"
                          style={{
                            borderColor: cssDomain === dom ? "rgba(6,182,212,0.5)" : "var(--border-subtle)",
                            color: cssDomain === dom ? "#22D3EE" : "var(--text-secondary)",
                          }}
                        >
                          {dom}
                        </button>
                      ))}
                    </div>
                  )}
                  <div className="flex items-center gap-1.5">
                    <input
                      value={cssDomain}
                      onChange={(e) => setCssDomain(e.target.value)}
                      placeholder="Domain (e.g. news.ycombinator.com)"
                      className="flex-1 h-7 px-2.5 rounded-lg border text-[11px] font-mono outline-none"
                      style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                    />
                    <button
                      type="button"
                      onClick={saveDomainCss}
                      className="h-7 px-3 rounded-lg border text-[11px] font-medium cursor-pointer hover:bg-white/5"
                      style={{ borderColor: "var(--border-subtle)", color: "#22D3EE" }}
                    >
                      Stage CSS
                    </button>
                  </div>
                  <textarea
                    rows={3}
                    value={cssCode}
                    onChange={(e) => setCssCode(e.target.value)}
                    placeholder="body { font-family: Inter, sans-serif !important; }"
                    className="w-full p-2.5 rounded-lg border text-[11px] font-mono outline-none resize-y"
                    style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                  />
                </div>
              </section>

              {/* Maintenance */}
              <div className="flex items-center justify-between gap-2 pt-1">
                <button
                  type="button"
                  onClick={async () => {
                    const count = await api.browserSleepAll();
                    await refreshBrowser();
                    pushToast(`Hibernated ${count} browser tab(s) — RAM reclaimed`, "success");
                  }}
                  className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl border text-[11px] cursor-pointer hover:bg-white/5"
                  style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                >
                  <Moon className="w-3.5 h-3.5" />
                  Hibernate All Tabs
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    await api.browserClearHistory();
                    pushToast("Cleared browsing history", "info");
                  }}
                  className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl border text-[11px] cursor-pointer hover:bg-rose-500/10 text-rose-400"
                  style={{ borderColor: "rgba(244,63,94,0.3)" }}
                >
                  <Trash2 className="w-3.5 h-3.5" />
                  Clear Browsing History
                </button>
              </div>
            </div>

            {/* Footer */}
            <div
              className="px-5 py-3 border-t flex items-center justify-end gap-2"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <button
                type="button"
                onClick={() => setBrowserCustomizeOpen(false)}
                className="px-3.5 py-1.5 rounded-xl border text-[12px] cursor-pointer hover:bg-white/5"
                style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
              >
                Cancel
              </button>
              <button
                type="button"
                disabled={saving}
                onClick={() => void handleSave()}
                className="px-4 py-1.5 rounded-xl text-[12px] font-semibold cursor-pointer transition-colors disabled:opacity-50"
                style={{ backgroundColor: "#06B6D4", color: "#041318" }}
              >
                {saving ? "Saving..." : "Save & Apply Live"}
              </button>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
