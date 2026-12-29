import React, { useMemo, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  Brain,
  ClipboardList,
  Copy,
  FilePenLine,
  Image as ImageIcon,
  Layers,
  Link2,
  ListPlus,
  Palette,
  Pin,
  Search,
  Trash2,
  Type,
} from "lucide-react";
import { springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type { ClipboardItem } from "../../types";

export const ClipboardVaultView: React.FC = () => {
  const {
    clipboardItems,
    refreshStudio,
    quickCapture,
    pushToast,
    handoffToStoryboard,
    handoffToCaptionDraft,
    launchAiPrompt,
  } = usePulse();
  const [filter, setFilter] = useState<"all" | "text" | "link" | "hex" | "image" | "pinned">("all");
  const [query, setQuery] = useState("");

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return clipboardItems.filter((item) => {
      if (filter === "pinned" && !item.pinned) return false;
      if (filter !== "all" && filter !== "pinned" && item.kind !== filter) return false;
      if (q && !item.content.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [clipboardItems, filter, query]);

  const sendToStoryboard = async (item: ClipboardItem) => {
    const cardType =
      item.kind === "image"
        ? "image"
        : item.kind === "hex"
          ? "palette"
          : item.kind === "link"
            ? "web"
            : "note";
    await handoffToStoryboard({
      cardType,
      title:
        item.kind === "image"
          ? item.content
          : item.kind === "hex"
            ? `Color ${item.content}`
            : item.content.slice(0, 36),
      assetHash: item.asset_hash,
      dataJson:
        item.kind === "hex"
          ? { swatches: [item.content] }
          : item.kind === "link"
            ? { url: item.content }
            : { body: item.content },
      openBoard: false,
    });
  };

  return (
    <div className="h-full overflow-y-auto px-6 py-5 max-w-5xl mx-auto space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold tracking-tight flex items-center gap-2">
            <ClipboardList className="w-5 h-5 text-cyan-400" />
            Rust Clipboard History Vault
          </h1>
          <p className="text-xs mt-0.5" style={{ color: "var(--text-muted)" }}>
            Automatically captures copied text, URLs, hex codes, and images into local SQLite + SHA-256 Asset Vault.
          </p>
        </div>

        <button
          onClick={async () => {
            await api.clearUnpinnedClipboard();
            await refreshStudio();
            pushToast("Cleared unpinned clipboard history", "info");
          }}
          className="px-3 py-1.5 rounded-xl border text-xs cursor-pointer hover:bg-rose-500/15 hover:text-rose-400"
          style={{ borderColor: "var(--border-subtle)", color: "var(--text-muted)" }}
        >
          Clear Unpinned
        </button>
      </div>

      {/* Search & Filter Row */}
      <div className="flex flex-wrap items-center gap-2">
        <div
          className="flex-1 min-w-[200px] flex items-center gap-2 px-3 py-2 rounded-xl border"
          style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
        >
          <Search className="w-3.5 h-3.5 opacity-50" />
          <input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search copied snippets, links, hex codes..."
            className="flex-1 bg-transparent text-xs outline-none"
          />
        </div>

        <div className="flex items-center gap-1">
          {(
            [
              { id: "all", label: "All" },
              { id: "image", label: "Images", icon: <ImageIcon className="w-3 h-3" /> },
              { id: "link", label: "Links", icon: <Link2 className="w-3 h-3" /> },
              { id: "hex", label: "Hex", icon: <Palette className="w-3 h-3" /> },
              { id: "text", label: "Text", icon: <Type className="w-3 h-3" /> },
              { id: "pinned", label: "Pinned", icon: <Pin className="w-3 h-3" /> },
            ] as const
          ).map((f) => {
            const active = filter === f.id;
            return (
              <button
                key={f.id}
                onClick={() => setFilter(f.id)}
                className="relative flex items-center gap-1 px-2.5 py-1.5 rounded-xl border text-xs font-medium cursor-pointer transition-colors"
                style={{
                  backgroundColor: active ? "transparent" : "var(--bg-surface)",
                  borderColor: active ? "transparent" : "var(--border-subtle)",
                  color: active ? "var(--accent-hover)" : "var(--text-secondary)",
                }}
              >
                {active && (
                  <motion.span
                    layoutId="clip-filter-pill"
                    transition={springs.pill}
                    className="absolute inset-0 rounded-xl border"
                    style={{
                      backgroundColor: "var(--accent-soft)",
                      borderColor: "var(--accent-border)",
                    }}
                  />
                )}
                <span className="relative z-10 flex items-center gap-1">
                  {"icon" in f && f.icon}
                  {f.label}
                </span>
              </button>
            );
          })}
        </div>
      </div>

      {/* Vault Grid */}
      {filtered.length === 0 ? (
        <div
          className="rounded-2xl border border-dashed p-12 text-center text-xs space-y-1.5"
          style={{ borderColor: "var(--border-strong)", color: "var(--text-muted)" }}
        >
          <ClipboardList className="w-8 h-8 mx-auto opacity-40" />
          <div className="font-medium" style={{ color: "var(--text-primary)" }}>
            Clipboard Vault is watching in the background
          </div>
          <p>Copy any text, link, hex color (#6366F1), or screenshot anywhere on Windows — it appears here instantly.</p>
        </div>
      ) : (
        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-3">
          <AnimatePresence mode="popLayout" initial={false}>
            {filtered.map((item) => (
              <motion.div
                key={item.id}
                layout="position"
                initial={{ opacity: 0, scale: 0.96 }}
                animate={{ opacity: 1, scale: 1 }}
                exit={{ opacity: 0, scale: 0.94, transition: { duration: 0.14 } }}
                transition={springs.layout}
              >
                <div
                  draggable
                  onDragStart={(e) => {
                    e.dataTransfer.setData("application/pulse-clip", JSON.stringify(item));
                    e.dataTransfer.setData("text/plain", item.content);
                  }}
                  className="h-full rounded-2xl border p-3.5 flex flex-col justify-between gap-3 surface-card"
                  style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                >
              <div className="space-y-2">
                <div className="flex items-center justify-between gap-2 text-[10.5px]">
                  <span className="font-mono uppercase px-1.5 py-0.5 rounded bg-white/10">
                    {item.kind}
                  </span>
                  <span className="font-mono opacity-45">{item.created_at.slice(11, 19)}</span>
                </div>

                {item.kind === "image" && (item.thumb_url || item.media_url) ? (
                  <img
                    src={item.thumb_url || item.media_url || ""}
                    alt={item.content}
                    className="w-full h-32 object-cover rounded-xl border bg-black/40"
                    style={{ borderColor: "var(--border-subtle)" }}
                  />
                ) : item.kind === "hex" ? (
                  <div className="flex items-center gap-3 p-2.5 rounded-xl border" style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}>
                    <div
                      className="w-10 h-10 rounded-lg border shrink-0 shadow-inner"
                      style={{ backgroundColor: item.content, borderColor: "rgba(255,255,255,0.2)" }}
                    />
                    <span className="font-mono text-sm font-bold">{item.content}</span>
                  </div>
                ) : (
                  <p className="text-xs leading-relaxed line-clamp-4 break-words selectable font-mono opacity-90">
                    {item.content}
                  </p>
                )}
              </div>

              <div className="flex items-center justify-between pt-2 border-t" style={{ borderColor: "var(--border-subtle)" }}>
                <div className="flex items-center gap-1">
                  <button
                    onClick={async () => {
                      await api.copyTextToClipboard(item.content);
                      pushToast("Copied back to system clipboard", "success");
                    }}
                    className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[10.5px] cursor-pointer hover:bg-white/5"
                    style={{ borderColor: "var(--border-subtle)" }}
                  >
                    <Copy className="w-3 h-3" /> Copy
                  </button>
                  <button
                    onClick={() => void sendToStoryboard(item)}
                    className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[10.5px] text-cyan-400 cursor-pointer hover:bg-cyan-500/15"
                    style={{ borderColor: "rgba(34,211,238,0.3)" }}
                    title="Drop onto active Storyboard"
                  >
                    <Layers className="w-3 h-3" /> Board
                  </button>
                  {item.kind !== "image" && (
                    <>
                      <button
                        onClick={() => void quickCapture(item.content.slice(0, 140))}
                        className="p-1 rounded-lg hover:bg-white/10 cursor-pointer opacity-70 hover:opacity-100"
                        title="Convert to Today Task"
                      >
                        <ListPlus className="w-3.5 h-3.5" />
                      </button>
                      <button
                        onClick={() => {
                          const lower = item.content.toLowerCase();
                          const plat = lower.includes("instagram")
                            ? "instagram"
                            : lower.includes("youtu")
                              ? "youtube"
                              : lower.includes("x.com") || lower.includes("twitter")
                                ? "x"
                                : "tiktok";
                          void handoffToCaptionDraft({
                            title: `Clip Draft · ${item.content.slice(0, 32)}`,
                            platform: plat,
                            hook: "",
                            caption: item.content,
                          });
                        }}
                        className="p-1 rounded-lg hover:bg-pink-500/15 hover:text-pink-300 cursor-pointer opacity-70 hover:opacity-100"
                        title="Turn into Caption Vault Draft"
                      >
                        <FilePenLine className="w-3.5 h-3.5" />
                      </button>
                      <button
                        onClick={() =>
                          launchAiPrompt(
                            `Work with this clipboard snippet (turn it into actionable tasks, a social hook, or a summary as appropriate):\n\n${item.content}`
                          )
                        }
                        className="p-1 rounded-lg hover:bg-indigo-500/15 hover:text-indigo-300 cursor-pointer opacity-70 hover:opacity-100"
                        title="Send to AI Studio"
                      >
                        <Brain className="w-3.5 h-3.5" />
                      </button>
                    </>
                  )}
                </div>

                <div className="flex items-center gap-0.5">
                  <button
                    onClick={async () => {
                      await api.toggleClipboardPin(item.id, !item.pinned);
                      await refreshStudio();
                    }}
                    className="p-1 rounded-lg hover:bg-white/10 cursor-pointer"
                    style={{ color: item.pinned ? "#F59E0B" : "var(--text-muted)" }}
                    title="Pin item"
                  >
                    <Pin className="w-3.5 h-3.5" />
                  </button>
                  <button
                    onClick={async () => {
                      await api.deleteClipboardItem(item.id);
                      await refreshStudio();
                    }}
                    className="p-1 rounded-lg hover:bg-rose-500/15 hover:text-rose-400 cursor-pointer"
                    style={{ color: "var(--text-muted)" }}
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>
                </div>
              </motion.div>
            ))}
          </AnimatePresence>
        </div>
      )}
    </div>
  );
};
