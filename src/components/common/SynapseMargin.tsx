import React, { useEffect, useState } from "react";
import {
  ArrowUpRight,
  Brain,
  ChevronLeft,
  ChevronRight,
  Copy,
  Plus,
  RefreshCw,
  Sparkles,
} from "lucide-react";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type { AppSection, SemanticMemoryHit } from "../../types";

interface SynapseMarginProps {
  query: string;
  excludeSourceId?: string;
  onInsert?: (text: string) => void;
  defaultOpen?: boolean;
}

const KIND_STYLE: Record<string, { label: string; color: string; section: AppSection }> = {
  note: { label: "Note", color: "#818CF8", section: "notes" },
  clipboard: { label: "Clip", color: "#22D3EE", section: "clipboard" },
  draft: { label: "Caption", color: "#FB7185", section: "drafts" },
  storyboard: { label: "Board", color: "#F59E0B", section: "storyboard" },
  automation: { label: "Flow", color: "#34D399", section: "automations" },
  mcp_tool: { label: "MCP", color: "#C084FC", section: "mcp" },
};

export const SynapseMargin: React.FC<SynapseMarginProps> = ({
  query,
  excludeSourceId,
  onInsert,
  defaultOpen = true,
}) => {
  const { setSection, setSelectedAutomationId, pushToast, brainStatus, refreshBrainStatus } =
    usePulse();
  const [open, setOpen] = useState(defaultOpen);
  const [hits, setHits] = useState<SemanticMemoryHit[]>([]);
  const [searching, setSearching] = useState(false);
  const [reindexing, setReindexing] = useState(false);

  useEffect(() => {
    if (!open) return;
    const trimmed = query.trim();
    if (trimmed.length < 3) {
      setHits([]);
      return;
    }
    const timer = window.setTimeout(() => {
      setSearching(true);
      api
        .searchSemanticMemory(trimmed.slice(0, 320), null, 7)
        .then((res) => {
          const filtered = excludeSourceId
            ? res.filter((h) => h.source_id !== excludeSourceId)
            : res;
          setHits(filtered.slice(0, 5));
        })
        .catch(() => setHits([]))
        .finally(() => setSearching(false));
    }, 360);
    return () => window.clearTimeout(timer);
  }, [query, excludeSourceId, open]);

  if (!open) {
    return (
      <div
        className="w-9 shrink-0 border-l flex flex-col items-center py-3 gap-3"
        style={{ backgroundColor: "var(--bg-rail)", borderColor: "var(--border-subtle)" }}
      >
        <button
          type="button"
          onClick={() => setOpen(true)}
          className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
          style={{ color: "var(--accent-hover)" }}
          title="Open Synapse Semantic Memory Margin"
        >
          <ChevronLeft className="w-3.5 h-3.5" />
        </button>
        <Brain className="w-3.5 h-3.5 opacity-55" />
        <span
          className="text-[10px] font-mono tracking-widest opacity-50 select-none"
          style={{ writingMode: "vertical-rl" }}
        >
          SYNAPSE
        </span>
      </div>
    );
  }

  return (
    <aside
      className="w-64 shrink-0 border-l flex flex-col min-h-0 overflow-hidden"
      style={{ backgroundColor: "var(--bg-rail)", borderColor: "var(--border-subtle)" }}
    >
      <div
        className="px-3 py-2.5 border-b flex items-center justify-between gap-1.5"
        style={{ borderColor: "var(--border-subtle)" }}
      >
        <div className="flex items-center gap-1.5 min-w-0">
          <Sparkles className="w-3.5 h-3.5 shrink-0" style={{ color: "var(--accent)" }} />
          <div className="min-w-0">
            <div className="text-[11.5px] font-semibold leading-tight truncate">Synapse Margin</div>
            <div className="text-[9.5px] font-mono opacity-55 truncate">
              {brainStatus
                ? `${brainStatus.indexed_memories} vec+FTS memories`
                : "sqlite-vec semantic"}
            </div>
          </div>
        </div>
        <div className="flex items-center gap-0.5 shrink-0">
          <button
            type="button"
            disabled={reindexing}
            onClick={async () => {
              setReindexing(true);
              try {
                const count = await api.reindexSemanticMemory();
                await refreshBrainStatus();
                pushToast(`Re-indexed ${count} semantic memories`, "success");
              } finally {
                setReindexing(false);
              }
            }}
            className="p-1 rounded-md hover:bg-white/10 cursor-pointer opacity-70 hover:opacity-100"
            title="Re-index semantic local memory"
          >
            <RefreshCw className={`w-3 h-3 ${reindexing ? "animate-spin" : ""}`} />
          </button>
          <button
            type="button"
            onClick={() => setOpen(false)}
            className="p-1 rounded-md hover:bg-white/10 cursor-pointer opacity-70 hover:opacity-100"
            title="Collapse Synapse Margin"
          >
            <ChevronRight className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      <div className="flex-1 overflow-y-auto p-2.5 space-y-2">
        {searching && (
          <div className="text-[10.5px] font-mono opacity-55 px-1">
            Recalling related memories...
          </div>
        )}

        {!searching && hits.length === 0 && (
          <div className="p-3 rounded-xl border border-dashed text-[11px] leading-relaxed opacity-55 space-y-1"
               style={{ borderColor: "var(--border-subtle)" }}>
            <div className="font-medium opacity-90">Quiet Semantic Recall</div>
            <div>
              As you write or storyboard, Synapse surfaces related past notes, captions, clipboard
              links, and flows locally via sqlite-vec + FTS5.
            </div>
          </div>
        )}

        {hits.map((hit) => {
          const meta = KIND_STYLE[hit.kind] ?? {
            label: hit.kind,
            color: "#94A3B8",
            section: "notes" as AppSection,
          };
          return (
            <div
              key={hit.id}
              className="rounded-xl border p-2.5 space-y-1.5 transition-colors hover:border-indigo-500/40"
              style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
            >
              <div className="flex items-center justify-between gap-1.5">
                <span
                  className="text-[9.5px] font-mono font-semibold uppercase px-1.5 py-0.5 rounded"
                  style={{ backgroundColor: `${meta.color}20`, color: meta.color }}
                >
                  {meta.label}
                </span>
                <span className="text-[9.5px] font-mono opacity-45">
                  {Math.min(99, Math.round(hit.score * 100))}%
                </span>
              </div>
              <div className="text-[11.5px] font-semibold leading-snug line-clamp-2">
                {hit.title}
              </div>
              <div
                className="text-[10.5px] leading-relaxed line-clamp-3"
                style={{ color: "var(--text-muted)" }}
              >
                {hit.snippet}
              </div>
              <div className="flex items-center gap-1 pt-0.5">
                {onInsert && (
                  <button
                    type="button"
                    onClick={() => onInsert(hit.snippet)}
                    className="flex items-center gap-0.5 px-1.5 py-0.5 rounded-md border text-[10px] hover:bg-white/10 cursor-pointer"
                    style={{ borderColor: "var(--border-subtle)", color: "var(--accent-hover)" }}
                    title="Insert snippet"
                  >
                    <Plus className="w-2.5 h-2.5" />
                    Insert
                  </button>
                )}
                <button
                  type="button"
                  onClick={async () => {
                    await api.copyTextToClipboard(hit.snippet);
                    pushToast("Copied memory snippet", "success");
                  }}
                  className="flex items-center gap-0.5 px-1.5 py-0.5 rounded-md border text-[10px] hover:bg-white/10 cursor-pointer"
                  style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                >
                  <Copy className="w-2.5 h-2.5" />
                  Copy
                </button>
                <button
                  type="button"
                  onClick={() => {
                    if (hit.kind === "automation") {
                      setSelectedAutomationId(hit.source_id);
                    }
                    setSection(meta.section);
                  }}
                  className="ml-auto p-1 rounded-md hover:bg-white/10 cursor-pointer opacity-65 hover:opacity-100"
                  title={`Open in ${meta.label}`}
                >
                  <ArrowUpRight className="w-3 h-3" />
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </aside>
  );
};
