import React, { useEffect, useMemo, useState } from "react";
import { useAutoAnimate } from "@formkit/auto-animate/react";
import { AnimatePresence, motion } from "motion/react";
import {
  Archive,
  CheckSquare,
  Compass,
  FolderKanban,
  FolderTree,
  Layers,
  Pin,
  RotateCcw,
  Search,
  ShieldAlert,
  Sparkles,
  Square,
  Trash2,
  Wand2,
  X,
} from "lucide-react";
import { springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { SpotlightCard } from "../fx";
import type {
  DarwinCleanupReport,
  DarwinDomainSummary,
  DarwinEdge,
  DarwinNode,
} from "../../types";
import { DARWIN_KIND_COLORS } from "./ConstellationCanvas";

interface DarwinVaultPanelProps {
  nodes: DarwinNode[];
  edges: DarwinEdge[];
  domains: DarwinDomainSummary[];
  discardedCount: number;
  onIsolateIn3D: (nodeId: string) => void;
  onRefresh: () => Promise<void>;
  onToast: (msg: string, tone?: "info" | "success" | "warning" | "error") => void;
}

const DOMAIN_PRESETS = [
  "Deep Research",
  "Trends & Signals",
  "Strategy & Goals",
  "Engineering & Code",
  "Creative Studio",
  "Daily Operations",
  "Personal Notes",
  "General",
];

const TIER_META: Record<string, { label: string; color: string; bg: string }> = {
  core: { label: "CORE", color: "#34D399", bg: "rgba(52, 211, 153, 0.14)" },
  research: { label: "RESEARCH", color: "#38BDF8", bg: "rgba(56, 189, 248, 0.14)" },
  inbox: { label: "INBOX", color: "#FBBF24", bg: "rgba(251, 191, 36, 0.13)" },
  archived: { label: "ARCHIVED", color: "#94A3B8", bg: "rgba(148, 163, 184, 0.12)" },
};

export const DarwinVaultPanel: React.FC<DarwinVaultPanelProps> = ({
  nodes,
  edges,
  domains,
  discardedCount,
  onIsolateIn3D,
  onRefresh,
  onToast,
}) => {
  const [selectedDomain, setSelectedDomain] = useState<string>("all");
  const [selectedFolder, setSelectedFolder] = useState<string>("all");
  const [tierFilter, setTierFilter] = useState<string>("all");
  const [search, setSearch] = useState("");
  const [sortBy, setSortBy] = useState<"quality" | "recent" | "importance" | "title">("quality");
  const [showTrash, setShowTrash] = useState(false);
  const [trashNodes, setTrashNodes] = useState<DarwinNode[]>([]);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [auditReport, setAuditReport] = useState<DarwinCleanupReport | null>(null);
  const [busy, setBusy] = useState(false);
  const [bulkDomain, setBulkDomain] = useState("Strategy & Goals");
  const [bulkTier, setBulkTier] = useState("core");
  const [confirmClearScope, setConfirmClearScope] = useState<{
    label: string;
    domain?: string | null;
    folder?: string | null;
    tier?: string | null;
    count: number;
  } | null>(null);
  const [vaultListRef] = useAutoAnimate<HTMLDivElement>({ duration: 220, easing: "ease-out" });

  const degreeMap = useMemo(() => {
    const m = new Map<string, number>();
    for (const e of edges) {
      m.set(e.source_id, (m.get(e.source_id) ?? 0) + 1);
      m.set(e.target_id, (m.get(e.target_id) ?? 0) + 1);
    }
    return m;
  }, [edges]);

  useEffect(() => {
    if (!showTrash) return;
    void api
      .darwinListDiscarded()
      .then(setTrashNodes)
      .catch(() => setTrashNodes([]));
  }, [showTrash, discardedCount]);

  const activeList = useMemo(() => {
    const src = showTrash ? trashNodes : nodes;
    const q = search.trim().toLowerCase();
    return src
      .filter((n) => {
        if (!showTrash) {
          if (selectedDomain !== "all" && (n.domain || "General") !== selectedDomain) return false;
          if (selectedFolder !== "all" && (n.folder || "Inbox") !== selectedFolder) return false;
          if (tierFilter !== "all" && (n.tier || "inbox") !== tierFilter) return false;
        }
        if (!q) return true;
        return (
          n.title.toLowerCase().includes(q) ||
          n.content.toLowerCase().includes(q) ||
          (n.domain || "").toLowerCase().includes(q) ||
          (n.folder || "").toLowerCase().includes(q) ||
          n.concepts.some((c) => c.toLowerCase().includes(q))
        );
      })
      .sort((a, b) => {
        if (sortBy === "recent") return b.updated_at.localeCompare(a.updated_at);
        if (sortBy === "importance") return b.importance - a.importance;
        if (sortBy === "title") return a.title.localeCompare(b.title);
        return (b.quality_score ?? 0.65) - (a.quality_score ?? 0.65);
      });
  }, [nodes, trashNodes, showTrash, selectedDomain, selectedFolder, tierFilter, search, sortBy]);

  const toggleSelect = (id: string) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const runAudit = async () => {
    setBusy(true);
    try {
      const report = await api.darwinCleanupAudit();
      setAuditReport(report);
      if (report.total_candidates === 0) {
        onToast("Vault audit clean — zero duplicate or low-signal clutter detected!", "success");
      } else {
        onToast(
          `Found ${report.duplicates.length} duplicate(s) and ${report.low_signal.length} low-signal item(s).`,
          "info"
        );
      }
    } catch (err) {
      onToast(`Audit failed: ${String(err)}`, "error");
    } finally {
      setBusy(false);
    }
  };

  const runAutoOrganize = async () => {
    setBusy(true);
    try {
      const res = await api.darwinAutoOrganize();
      await onRefresh();
      onToast(
        `Structurally organized ${res.organized_count} stars across ${res.domains_count} Knowledge Domains!`,
        "success"
      );
    } catch (err) {
      onToast(`Auto-organize failed: ${String(err)}`, "error");
    } finally {
      setBusy(false);
    }
  };

  const discardIds = async (ids: string[], permanent = false) => {
    if (ids.length === 0) return;
    setBusy(true);
    try {
      const res = await api.darwinDiscardNodes(ids, permanent);
      setSelectedIds(new Set());
      if (auditReport) {
        const dropSet = new Set(ids);
        const dups = auditReport.duplicates.filter((d) => !dropSet.has(d.node_id));
        const low = auditReport.low_signal.filter((d) => !dropSet.has(d.node_id));
        setAuditReport({
          duplicates: dups,
          low_signal: low,
          total_candidates: dups.length + low.length,
        });
      }
      await onRefresh();
      if (showTrash) {
        const refreshedTrash = await api.darwinListDiscarded();
        setTrashNodes(refreshedTrash);
      }
      onToast(
        permanent
          ? `Permanently deleted ${res.discarded_count} star(s).`
          : `Moved ${res.discarded_count} star(s) to DARWIN Trash (recoverable).`,
        "info"
      );
    } catch (err) {
      onToast(`Discard failed: ${String(err)}`, "error");
    } finally {
      setBusy(false);
    }
  };

  const clearScope = async (
    scope: { label: string; domain?: string | null; folder?: string | null; tier?: string | null },
    permanent: boolean
  ) => {
    setBusy(true);
    try {
      const res = await api.darwinClearVaultScope({
        domain: scope.domain ?? null,
        folder: scope.folder ?? null,
        tier: scope.tier ?? null,
        permanent,
      });
      setConfirmClearScope(null);
      setSelectedIds(new Set());
      if (!scope.domain && !scope.folder && !scope.tier) {
        setSelectedDomain("all");
        setSelectedFolder("all");
        setTierFilter("all");
      } else if (scope.folder) {
        setSelectedFolder("all");
      } else if (scope.domain) {
        setSelectedDomain("all");
        setSelectedFolder("all");
      }
      await onRefresh();
      onToast(
        permanent
          ? `Permanently deleted ${res.discarded_count} star(s) from ${scope.label}.`
          : `Moved ${res.discarded_count} star(s) from ${scope.label} to DARWIN Trash (recoverable).`,
        "info"
      );
    } catch (err) {
      onToast(`Clear failed: ${String(err)}`, "error");
    } finally {
      setBusy(false);
    }
  };

  const restoreIds = async (ids: string[]) => {
    if (ids.length === 0) return;
    setBusy(true);
    try {
      const count = await api.darwinRestoreNodes(ids);
      setSelectedIds(new Set());
      await onRefresh();
      const refreshedTrash = await api.darwinListDiscarded();
      setTrashNodes(refreshedTrash);
      onToast(`Restored ${count} star(s) back into DARWIN Constellation!`, "success");
    } catch (err) {
      onToast(`Restore failed: ${String(err)}`, "error");
    } finally {
      setBusy(false);
    }
  };

  const applyBulkOrganize = async () => {
    const ids = Array.from(selectedIds);
    if (ids.length === 0) return;
    setBusy(true);
    try {
      await Promise.all(
        ids.map((id) =>
          api.darwinUpdateNode({
            id,
            domain: bulkDomain,
            tier: bulkTier,
          })
        )
      );
      setSelectedIds(new Set());
      await onRefresh();
      onToast(`Moved ${ids.length} star(s) to ${bulkDomain} (${bulkTier.toUpperCase()})`, "success");
    } catch (err) {
      onToast(`Bulk move failed: ${String(err)}`, "error");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="h-full w-full flex overflow-hidden bg-[#030712]">
      {/* LEFT STRUCTURED KNOWLEDGE TAXONOMY TREE */}
      <aside
        className="w-56 shrink-0 border-r flex flex-col overflow-hidden"
        style={{
          backgroundColor: "rgba(5, 11, 22, 0.92)",
          borderColor: "rgba(34, 211, 238, 0.14)",
        }}
      >
        <div className="px-3 py-2.5 border-b border-cyan-500/15 flex items-center justify-between">
          <div className="flex items-center gap-1.5 text-[11px] font-bold tracking-wide text-cyan-200 uppercase">
            <FolderTree className="w-3.5 h-3.5 text-cyan-400" />
            Knowledge Vault
          </div>
          <span className="text-[10px] font-mono text-slate-400">{nodes.length}</span>
        </div>

        <div className="flex-1 overflow-y-auto p-2 space-y-1">
          <button
            type="button"
            data-noca-label="Vault All Knowledge"
            onClick={() => {
              setShowTrash(false);
              setSelectedDomain("all");
              setSelectedFolder("all");
            }}
            className={`w-full px-2.5 py-1.5 rounded-xl text-[11.5px] font-medium flex items-center justify-between cursor-pointer transition-colors ${
              !showTrash && selectedDomain === "all"
                ? "bg-cyan-500/18 text-cyan-200 border border-cyan-400/35"
                : "text-slate-300 hover:bg-white/5 border border-transparent"
            }`}
          >
            <span className="flex items-center gap-1.5">
              <Layers className="w-3.5 h-3.5 text-cyan-400" />
              All Knowledge
            </span>
            <span className="font-mono text-[10px] opacity-75">{nodes.length}</span>
          </button>

          <div className="pt-2 pb-1 px-2 text-[9.5px] font-bold uppercase tracking-wider text-slate-500">
            Domains & Folders
          </div>
          {domains.map((dom) => {
            const activeDom = !showTrash && selectedDomain === dom.domain;
            return (
              <div key={dom.domain} className="space-y-0.5">
                <div
                  className={`group w-full px-2 py-1.5 rounded-xl text-[11px] font-medium flex items-center justify-between transition-colors ${
                    activeDom && selectedFolder === "all"
                      ? "bg-cyan-500/16 text-cyan-200 border border-cyan-400/30"
                      : "text-slate-300 hover:bg-white/5 border border-transparent"
                  }`}
                >
                  <button
                    type="button"
                    onClick={() => {
                      setShowTrash(false);
                      setSelectedDomain(dom.domain);
                      setSelectedFolder("all");
                      setConfirmClearScope(null);
                    }}
                    className="flex-1 min-w-0 truncate flex items-center gap-1.5 text-left cursor-pointer"
                  >
                    <FolderKanban className="w-3 h-3 text-emerald-400/80 shrink-0" />
                    <span className="truncate">{dom.domain}</span>
                  </button>
                  <div className="flex items-center gap-1 shrink-0 ml-1">
                    <span className="font-mono text-[10px] text-slate-400">{dom.count}</span>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={(e) => {
                        e.stopPropagation();
                        setConfirmClearScope({
                          label: `Domain "${dom.domain}"`,
                          domain: dom.domain,
                          count: dom.count,
                        });
                      }}
                      title={`Delete all ${dom.count} stars in ${dom.domain}`}
                      className="p-0.5 rounded text-slate-500 opacity-0 group-hover:opacity-100 hover:text-rose-300 hover:bg-rose-500/15 cursor-pointer transition-opacity"
                    >
                      <Trash2 className="w-3 h-3" />
                    </button>
                  </div>
                </div>
                {activeDom && dom.folders.length > 0 && (
                  <div className="pl-5 space-y-0.5">
                    {dom.folders.map((folder) => {
                      const folderCount = nodes.filter(
                        (n) => (n.domain || "General") === dom.domain && (n.folder || "Inbox") === folder
                      ).length;
                      return (
                        <div
                          key={folder}
                          className={`group w-full px-2 py-1 rounded-lg text-[10.5px] flex items-center justify-between transition-colors ${
                            selectedFolder === folder
                              ? "bg-emerald-500/15 text-emerald-300 font-semibold"
                              : "text-slate-400 hover:text-slate-200 hover:bg-white/5"
                          }`}
                        >
                          <button
                            type="button"
                            onClick={() => {
                              setSelectedFolder(folder);
                              setConfirmClearScope(null);
                            }}
                            className="flex-1 min-w-0 text-left truncate cursor-pointer"
                          >
                            └ {folder}
                          </button>
                          <button
                            type="button"
                            disabled={busy}
                            onClick={(e) => {
                              e.stopPropagation();
                              setConfirmClearScope({
                                label: `Folder "${dom.domain} / ${folder}"`,
                                domain: dom.domain,
                                folder,
                                count: folderCount,
                              });
                            }}
                            title={`Delete all ${folderCount} stars in folder "${folder}"`}
                            className="p-0.5 rounded text-slate-500 opacity-0 group-hover:opacity-100 hover:text-rose-300 hover:bg-rose-500/15 cursor-pointer shrink-0 transition-opacity"
                          >
                            <Trash2 className="w-2.5 h-2.5" />
                          </button>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            );
          })}
        </div>

        {/* Delete Everything + Trash Bin Footer */}
        <div className="p-2 border-t border-cyan-500/15 space-y-1.5">
          {nodes.length > 0 && (
            <button
              type="button"
              data-noca-label="Delete All Vault Knowledge"
              disabled={busy}
              onClick={() => {
                setShowTrash(false);
                setConfirmClearScope({
                  label: "the ENTIRE DARWIN Knowledge Vault",
                  domain: null,
                  folder: null,
                  tier: null,
                  count: nodes.length,
                });
              }}
              className="w-full px-2.5 py-1.5 rounded-xl text-[10.5px] font-semibold flex items-center justify-between cursor-pointer border border-rose-500/25 bg-rose-500/8 text-rose-300/90 hover:bg-rose-500/18 transition-colors"
            >
              <span className="flex items-center gap-1.5">
                <Trash2 className="w-3 h-3" />
                Delete Everything
              </span>
              <span className="font-mono text-[9.5px]">{nodes.length}</span>
            </button>
          )}
          <button
            type="button"
            data-noca-label="DARWIN Trash Bin"
            onClick={() => {
              setShowTrash((v) => !v);
              setSelectedIds(new Set());
            }}
            className={`w-full px-2.5 py-2 rounded-xl text-[11px] font-semibold flex items-center justify-between cursor-pointer transition-colors ${
              showTrash
                ? "bg-rose-500/18 text-rose-300 border border-rose-500/35"
                : "text-slate-400 hover:text-rose-300 hover:bg-rose-500/10 border border-transparent"
            }`}
          >
            <span className="flex items-center gap-1.5">
              <Trash2 className="w-3.5 h-3.5" />
              Discarded Trash
            </span>
            <span className="font-mono text-[10px]">{discardedCount}</span>
          </button>
        </div>
      </aside>

      {/* MAIN STRUCTURED EXPLORER */}
      <div className="flex-1 min-w-0 flex flex-col overflow-hidden">
        {/* Top Controls */}
        <div
          className="px-4 py-2.5 border-b flex flex-wrap items-center justify-between gap-2 shrink-0"
          style={{
            backgroundColor: "rgba(6, 13, 25, 0.85)",
            borderColor: "rgba(34, 211, 238, 0.14)",
          }}
        >
          <div className="flex items-center gap-2 flex-wrap">
            <div className="flex items-center gap-1.5 h-8 px-2.5 rounded-xl border border-cyan-500/20 bg-slate-950/80">
              <Search className="w-3.5 h-3.5 text-cyan-400/70" />
              <input
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder={showTrash ? "Search discarded stars..." : "Search domains, concepts, facts..."}
                className="bg-transparent text-[11.5px] text-slate-100 outline-none w-48"
              />
            </div>

            {!showTrash && (
              <div className="flex items-center gap-1">
                {["all", "core", "research", "inbox", "archived"].map((t) => (
                  <button
                    key={t}
                    type="button"
                    onClick={() => setTierFilter(t)}
                    className={`px-2 py-1 rounded-lg text-[10px] font-bold uppercase cursor-pointer border transition-colors ${
                      tierFilter === t
                        ? "bg-cyan-500/18 text-cyan-200 border-cyan-400/40"
                        : "text-slate-400 border-slate-800 hover:text-slate-200"
                    }`}
                  >
                    {t}
                  </button>
                ))}
              </div>
            )}

            <select
              value={sortBy}
              onChange={(e) => setSortBy(e.target.value as typeof sortBy)}
              className="h-8 px-2 rounded-xl border border-slate-800 bg-slate-950/90 text-[11px] text-slate-300 outline-none cursor-pointer"
            >
              <option value="quality">Sort: Signal Quality</option>
              <option value="importance">Sort: Importance</option>
              <option value="recent">Sort: Recently Updated</option>
              <option value="title">Sort: A–Z</option>
            </select>
          </div>

          <div className="flex items-center gap-1.5">
            {showTrash ? (
              <button
                type="button"
                disabled={busy || trashNodes.length === 0}
                onClick={async () => {
                  setBusy(true);
                  try {
                    const n = await api.darwinPurgeTrash();
                    setTrashNodes([]);
                    await onRefresh();
                    onToast(`Permanently emptied ${n} discarded star(s).`, "info");
                  } finally {
                    setBusy(false);
                  }
                }}
                className="h-8 px-3 rounded-xl border border-rose-500/40 bg-rose-500/15 text-rose-300 text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-40 hover:bg-rose-500/25"
              >
                <Trash2 className="w-3.5 h-3.5" />
                Empty Trash
              </button>
            ) : (
              <>
                <button
                  type="button"
                  data-noca-label="Audit Noise and Duplicates"
                  disabled={busy}
                  onClick={() => void runAudit()}
                  className="h-8 px-2.5 rounded-xl border border-amber-400/35 bg-amber-500/12 text-amber-300 text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer hover:bg-amber-500/20"
                >
                  <ShieldAlert className="w-3.5 h-3.5" />
                  Audit Noise
                </button>
                <button
                  type="button"
                  data-noca-label="Auto Organize Vault"
                  disabled={busy}
                  onClick={() => void runAutoOrganize()}
                  className="h-8 px-3 rounded-xl border border-emerald-400/40 bg-emerald-500/15 text-emerald-300 text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer hover:bg-emerald-500/25"
                >
                  <Wand2 className="w-3.5 h-3.5" />
                  Auto-Organize
                </button>
                {activeList.length > 0 && (
                  <button
                    type="button"
                    data-noca-label="Delete All In Section"
                    disabled={busy}
                    onClick={() => {
                      const hasScope =
                        selectedDomain !== "all" || selectedFolder !== "all" || tierFilter !== "all";
                      const parts: string[] = [];
                      if (selectedDomain !== "all") parts.push(selectedDomain);
                      if (selectedFolder !== "all") parts.push(selectedFolder);
                      if (tierFilter !== "all") parts.push(`${tierFilter.toUpperCase()} tier`);
                      setConfirmClearScope({
                        label: hasScope ? `section "${parts.join(" · ")}"` : "All Knowledge Vault",
                        domain: selectedDomain !== "all" ? selectedDomain : null,
                        folder: selectedFolder !== "all" ? selectedFolder : null,
                        tier: tierFilter !== "all" ? tierFilter : null,
                        count: activeList.length,
                      });
                    }}
                    className="h-8 px-2.5 rounded-xl border border-rose-500/35 bg-rose-500/12 text-rose-300 text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer hover:bg-rose-500/22"
                    title="Delete every star in the currently filtered Vault section"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                    Delete Section ({activeList.length})
                  </button>
                )}
              </>
            )}
          </div>
        </div>

        {/* INLINE 2-CHOICE SECTION / FULL-VAULT DELETE CONFIRMATION BAR */}
        <AnimatePresence>
          {confirmClearScope && !showTrash && (
            <motion.div
              initial={{ opacity: 0, height: 0 }}
              animate={{ opacity: 1, height: "auto" }}
              exit={{ opacity: 0, height: 0 }}
              transition={springs.snappy}
              className="border-b border-rose-500/40 bg-rose-950/35 px-4 py-2.5 flex flex-wrap items-center justify-between gap-2 shrink-0"
            >
              <div className="flex items-center gap-2 text-[11.5px] font-semibold text-rose-200">
                <Trash2 className="w-4 h-4 text-rose-400 shrink-0" />
                <span>
                  Clear <strong>{confirmClearScope.count}</strong> star(s) in{" "}
                  <strong>{confirmClearScope.label}</strong>?
                </span>
              </div>
              <div className="flex items-center gap-1.5 flex-wrap">
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void clearScope(confirmClearScope, false)}
                  className="px-2.5 py-1 rounded-lg bg-amber-500/20 border border-amber-400/45 text-amber-200 text-[11px] font-semibold cursor-pointer hover:bg-amber-500/30"
                >
                  Move All to Trash (Recoverable)
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void clearScope(confirmClearScope, true)}
                  className="px-2.5 py-1 rounded-lg bg-rose-500/25 border border-rose-400/55 text-rose-100 text-[11px] font-semibold cursor-pointer hover:bg-rose-500/40"
                >
                  Delete Permanently
                </button>
                <button
                  type="button"
                  onClick={() => setConfirmClearScope(null)}
                  className="px-2 py-1 rounded-lg text-[11px] text-slate-300 hover:text-white cursor-pointer"
                >
                  Cancel
                </button>
              </div>
            </motion.div>
          )}
        </AnimatePresence>

        {/* NOISE & DUPLICATES AUDIT BANNER */}
        <AnimatePresence>
          {auditReport && auditReport.total_candidates > 0 && !showTrash && (
            <motion.div
              initial={{ opacity: 0, height: 0 }}
              animate={{ opacity: 1, height: "auto" }}
              exit={{ opacity: 0, height: 0 }}
              transition={springs.snappy}
              className="border-b border-amber-500/30 bg-amber-950/25 px-4 py-3 space-y-2 shrink-0"
            >
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-[11.5px] font-bold text-amber-200">
                  <Sparkles className="w-4 h-4 text-amber-400" />
                  DARWIN Signal Hygiene Audit: {auditReport.duplicates.length} duplicate(s) ·{" "}
                  {auditReport.low_signal.length} low-signal item(s)
                </div>
                <div className="flex items-center gap-1.5">
                  {auditReport.duplicates.length > 0 && (
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() =>
                        void discardIds(auditReport.duplicates.map((d) => d.node_id))
                      }
                      className="px-2.5 py-1 rounded-lg bg-rose-500/20 border border-rose-500/40 text-rose-200 text-[10.5px] font-semibold cursor-pointer hover:bg-rose-500/30"
                    >
                      Discard All Duplicates ({auditReport.duplicates.length})
                    </button>
                  )}
                  {auditReport.low_signal.length > 0 && (
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() =>
                        void discardIds(auditReport.low_signal.map((d) => d.node_id))
                      }
                      className="px-2.5 py-1 rounded-lg bg-amber-500/20 border border-amber-500/40 text-amber-200 text-[10.5px] font-semibold cursor-pointer hover:bg-amber-500/30"
                    >
                      Discard All Noise ({auditReport.low_signal.length})
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => setAuditReport(null)}
                    className="p-1 rounded-lg text-slate-400 hover:text-white cursor-pointer"
                  >
                    <X className="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>
              <div className="flex flex-wrap gap-1.5 max-h-24 overflow-y-auto">
                {[...auditReport.duplicates, ...auditReport.low_signal].slice(0, 14).map((c) => (
                  <div
                    key={c.node_id}
                    className="inline-flex items-center gap-1.5 px-2 py-1 rounded-lg border border-amber-400/25 bg-slate-950/75 text-[10.5px]"
                  >
                    <span className="text-slate-200 font-medium max-w-[160px] truncate">
                      {c.title}
                    </span>
                    <span className="text-amber-300/80 text-[9.5px] truncate max-w-[170px]">
                      · {c.reason}
                    </span>
                    <button
                      type="button"
                      onClick={() => void discardIds([c.node_id])}
                      className="text-rose-400 hover:text-rose-200 cursor-pointer"
                      title="Discard this star"
                    >
                      <Trash2 className="w-3 h-3" />
                    </button>
                  </div>
                ))}
              </div>
            </motion.div>
          )}
        </AnimatePresence>

        {/* BULK SELECTION ACTION BAR */}
        <AnimatePresence>
          {selectedIds.size > 0 && (
            <motion.div
              initial={{ opacity: 0, y: -8 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -8 }}
              className="px-4 py-2 border-b border-cyan-500/25 bg-cyan-950/35 flex flex-wrap items-center justify-between gap-2 shrink-0"
            >
              <span className="text-[11.5px] font-semibold text-cyan-200">
                {selectedIds.size} star(s) selected
              </span>
              <div className="flex items-center gap-1.5 flex-wrap">
                {showTrash ? (
                  <>
                    <button
                      type="button"
                      onClick={() => void restoreIds(Array.from(selectedIds))}
                      className="px-2.5 py-1 rounded-lg bg-emerald-500/20 border border-emerald-400/40 text-emerald-200 text-[11px] font-semibold flex items-center gap-1 cursor-pointer"
                    >
                      <RotateCcw className="w-3 h-3" />
                      Restore
                    </button>
                    <button
                      type="button"
                      onClick={() => void discardIds(Array.from(selectedIds), true)}
                      className="px-2.5 py-1 rounded-lg bg-rose-500/25 border border-rose-500/45 text-rose-200 text-[11px] font-semibold flex items-center gap-1 cursor-pointer"
                    >
                      <Trash2 className="w-3 h-3" />
                      Delete Permanently
                    </button>
                  </>
                ) : (
                  <>
                    <select
                      value={bulkDomain}
                      onChange={(e) => setBulkDomain(e.target.value)}
                      className="h-7 px-2 rounded-lg border border-cyan-500/30 bg-slate-950 text-[10.5px] text-slate-200"
                    >
                      {DOMAIN_PRESETS.map((d) => (
                        <option key={d} value={d}>
                          {d}
                        </option>
                      ))}
                    </select>
                    <select
                      value={bulkTier}
                      onChange={(e) => setBulkTier(e.target.value)}
                      className="h-7 px-2 rounded-lg border border-cyan-500/30 bg-slate-950 text-[10.5px] text-slate-200"
                    >
                      <option value="core">Core</option>
                      <option value="research">Research</option>
                      <option value="inbox">Inbox</option>
                      <option value="archived">Archived</option>
                    </select>
                    <button
                      type="button"
                      onClick={() => void applyBulkOrganize()}
                      className="px-2.5 py-1 rounded-lg bg-cyan-500/20 border border-cyan-400/40 text-cyan-200 text-[11px] font-semibold cursor-pointer"
                    >
                      Move Selected
                    </button>
                    <button
                      type="button"
                      onClick={() => void discardIds(Array.from(selectedIds), false)}
                      className="px-2.5 py-1 rounded-lg bg-rose-500/20 border border-rose-500/40 text-rose-200 text-[11px] font-semibold flex items-center gap-1 cursor-pointer"
                    >
                      <Trash2 className="w-3 h-3" />
                      Discard Selected
                    </button>
                  </>
                )}
                <button
                  type="button"
                  onClick={() => setSelectedIds(new Set())}
                  className="px-2 py-1 text-[10.5px] text-slate-400 hover:text-white cursor-pointer"
                >
                  Clear
                </button>
              </div>
            </motion.div>
          )}
        </AnimatePresence>

        {/* STRUCTURED KNOWLEDGE LIST */}
        <div ref={vaultListRef} className="flex-1 overflow-y-auto p-3.5 space-y-2">
          {activeList.length === 0 ? (
            <div className="h-52 flex flex-col items-center justify-center text-center gap-2 text-slate-400">
              <Archive className="w-8 h-8 opacity-40" />
              <div className="text-[13px] font-semibold text-slate-300">
                {showTrash ? "Trash is empty" : "No matching stars in this view"}
              </div>
              <p className="text-[11px] max-w-sm">
                {showTrash
                  ? "Discarded useless/duplicate stars appear here safely until you restore or empty Trash."
                  : "Try switching domains/tiers or run Auto-Organize to classify your entire DARWIN knowledge base."}
              </p>
            </div>
          ) : (
            activeList.map((star) => {
              const checked = selectedIds.has(star.id);
              const kindMeta = DARWIN_KIND_COLORS[star.kind] ?? {
                color: "#94A3B8",
                label: star.kind,
              };
              const tier = TIER_META[star.tier || "inbox"] ?? TIER_META.inbox;
              const qPct = Math.round((star.quality_score ?? 0.65) * 100);
              const deg = degreeMap.get(star.id) ?? 0;

              return (
                <SpotlightCard
                  key={star.id}
                  spotlightColor={kindMeta.color}
                  intensity={0.12}
                  borderGlow={0.55}
                  proximity={56}
                  surfaceColor={checked ? "rgba(8, 51, 68, 0.34)" : "rgba(2, 6, 23, 0.68)"}
                  borderColor={checked ? "rgba(34, 211, 238, 0.52)" : "rgba(34, 211, 238, 0.16)"}
                  className="p-3 rounded-2xl flex items-start gap-3"
                >
                  <button
                    type="button"
                    onClick={() => toggleSelect(star.id)}
                    className="mt-0.5 text-slate-400 hover:text-cyan-300 cursor-pointer shrink-0"
                  >
                    {checked ? (
                      <CheckSquare className="w-4 h-4 text-cyan-400" />
                    ) : (
                      <Square className="w-4 h-4" />
                    )}
                  </button>

                  <div className="flex-1 min-w-0 space-y-1">
                    <div className="flex items-center gap-1.5 flex-wrap">
                      <span
                        className="w-2 h-2 rounded-full shrink-0"
                        style={{
                          backgroundColor: kindMeta.color,
                          boxShadow: `0 0 8px ${kindMeta.color}`,
                        }}
                      />
                      <span className="text-[12.5px] font-bold text-slate-100 truncate">
                        {star.title}
                      </span>
                      <span
                        className="px-1.5 py-0.5 rounded text-[9px] font-bold font-mono"
                        style={{ backgroundColor: tier.bg, color: tier.color }}
                      >
                        {tier.label}
                      </span>
                      <span className="text-[10px] font-mono text-slate-400">
                        {star.domain || "General"} › {star.folder || "Inbox"}
                      </span>
                    </div>

                    {(star.evolved_summary || star.content) && (
                      <p className="text-[11px] text-slate-400 line-clamp-2 leading-relaxed">
                        {star.evolved_summary || star.content}
                      </p>
                    )}

                    <div className="flex items-center gap-3 text-[10px] font-mono text-slate-500 pt-0.5 flex-wrap">
                      <span
                        style={{
                          color: qPct >= 70 ? "#34D399" : qPct >= 45 ? "#22D3EE" : "#FB7185",
                        }}
                      >
                        Signal {qPct}%
                      </span>
                      <span>{deg} synapses</span>
                      <span>{star.constellation_name}</span>
                      {star.concepts.slice(0, 4).map((c) => (
                        <span
                          key={c}
                          className="px-1.5 py-0.5 rounded bg-white/5 text-cyan-300/80"
                        >
                          #{c}
                        </span>
                      ))}
                    </div>
                  </div>

                  <div className="flex items-center gap-1 shrink-0">
                    {showTrash ? (
                      <>
                        <button
                          type="button"
                          onClick={() => void restoreIds([star.id])}
                          className="px-2 py-1 rounded-lg bg-emerald-500/15 border border-emerald-400/35 text-emerald-300 text-[10.5px] font-semibold cursor-pointer hover:bg-emerald-500/25"
                        >
                          Restore
                        </button>
                        <button
                          type="button"
                          onClick={() => void discardIds([star.id], true)}
                          className="p-1.5 rounded-lg hover:bg-rose-500/20 text-slate-400 hover:text-rose-300 cursor-pointer"
                          title="Delete permanently"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </>
                    ) : (
                      <>
                        <button
                          type="button"
                          onClick={() => onIsolateIn3D(star.id)}
                          className="px-2 py-1 rounded-lg bg-cyan-500/14 border border-cyan-400/30 text-cyan-200 text-[10.5px] font-semibold flex items-center gap-1 cursor-pointer hover:bg-cyan-500/25"
                          title="Fly to and isolate this star in 3D Constellations"
                        >
                          <Compass className="w-3 h-3" />
                          Isolate 3D
                        </button>
                        <button
                          type="button"
                          onClick={async () => {
                            await api.darwinUpdateNode({
                              id: star.id,
                              pinned: !star.pinned,
                              tier: !star.pinned ? "core" : star.tier,
                            });
                            await onRefresh();
                          }}
                          className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
                          style={{ color: star.pinned ? "#22D3EE" : "#64748B" }}
                          title={star.pinned ? "Unpin Core star" : "Pin as Core Evergreen knowledge"}
                        >
                          <Pin className="w-3.5 h-3.5" />
                        </button>
                        <button
                          type="button"
                          onClick={() => void discardIds([star.id], false)}
                          className="p-1.5 rounded-lg hover:bg-rose-500/20 text-slate-400 hover:text-rose-400 cursor-pointer"
                          title="Discard to DARWIN Trash"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </>
                    )}
                  </div>
                </SpotlightCard>
              );
            })
          )}
        </div>
      </div>
    </div>
  );
};
