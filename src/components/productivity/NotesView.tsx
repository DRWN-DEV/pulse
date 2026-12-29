import React, { useEffect, useState } from "react";
import {
  Brain,
  Copy,
  ExternalLink,
  Eye,
  FilePenLine,
  FileText,
  Globe,
  Layers,
  ListPlus,
  PenLine,
  Pin,
  Plus,
  Trash2,
} from "lucide-react";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import { AutoGrowTextarea } from "../common/AutoGrowTextarea";
import { SynapseMargin } from "../common/SynapseMargin";

export const NotesView: React.FC<{ compact?: boolean }> = ({ compact }) => {
  const {
    notes,
    tasks,
    socialAccounts,
    refreshProductivity,
    pushToast,
    handoffToTask,
    handoffToStoryboard,
    handoffToCaptionDraft,
    openSocialSplitView,
    launchAiPrompt,
  } = usePulse();
  const [selectedId, setSelectedId] = useState<string | null>(notes[0]?.id ?? null);
  const [preview, setPreview] = useState(false);
  const [title, setTitle] = useState("");
  const [content, setContent] = useState("");
  const [creating, setCreating] = useState(false);

  const activeNote = notes.find((n) => n.id === selectedId) ?? notes[0] ?? null;

  useEffect(() => {
    if (activeNote) {
      setSelectedId(activeNote.id);
      setTitle(activeNote.title);
      setContent(activeNote.content_md);
    }
  }, [activeNote?.id]);

  const handleNew = async () => {
    if (creating) return;
    setCreating(true);
    try {
      const created = await api.createNote({
        title: "Untitled Draft",
        content_md: "# Draft\n\nWrite ideas, post hooks, or meeting notes...",
      });
      await refreshProductivity();
      setSelectedId(created.id);
      setTitle(created.title);
      setContent(created.content_md);
      setPreview(false);
    } catch (err) {
      pushToast(`Could not create note: ${String(err)}`, "error");
    } finally {
      setCreating(false);
    }
  };

  const commitSave = async () => {
    if (!activeNote) return;
    if (title !== activeNote.title || content !== activeNote.content_md) {
      try {
        await api.updateNote({ id: activeNote.id, title: title.trim() || "Untitled", content_md: content });
        await refreshProductivity();
      } catch (err) {
        pushToast(`Could not save note: ${String(err)}`, "error");
      }
    }
  };

  const renderMarkdownPreview = (md: string) => {
    return md.split("\n").map((line, i) => {
      if (line.startsWith("### ")) return <h3 key={i} className="text-sm font-semibold mt-3 mb-1">{line.slice(4)}</h3>;
      if (line.startsWith("## ")) return <h2 key={i} className="text-base font-semibold mt-3 mb-1">{line.slice(3)}</h2>;
      if (line.startsWith("# ")) return <h1 key={i} className="text-lg font-bold mt-3 mb-1">{line.slice(2)}</h1>;
      if (line.startsWith("- ") || line.startsWith("* ")) {
        return <li key={i} className="ml-4 list-disc text-xs leading-relaxed">{line.slice(2)}</li>;
      }
      if (!line.trim()) return <div key={i} className="h-2" />;
      return <p key={i} className="text-xs leading-relaxed">{line}</p>;
    });
  };

  return (
    <div className={`h-full flex ${compact ? "flex-col" : "flex-row"} overflow-hidden`}>
      {/* Notes List Pane */}
      <div
        className={`${compact ? "h-36 border-b" : "w-64 border-r"} shrink-0 flex flex-col p-3`}
        style={{ backgroundColor: "var(--bg-rail)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex items-center justify-between mb-2.5">
          <span className="text-xs font-semibold flex items-center gap-1.5">
            <FileText className="w-3.5 h-3.5" style={{ color: "var(--accent)" }} />
            Scratchpad ({notes.length})
          </span>
          <button
            type="button"
            disabled={creating}
            onClick={() => void handleNew()}
            className="flex items-center gap-1 px-2 py-1 rounded-lg text-[11px] font-medium text-white cursor-pointer disabled:opacity-50"
            style={{ backgroundColor: "var(--accent)" }}
          >
            <Plus className="w-3 h-3" /> {creating ? "..." : "New"}
          </button>
        </div>

        <div className="flex-1 overflow-y-auto space-y-1">
          {notes.map((n) => {
            const active = activeNote?.id === n.id;
            const linkedSocial = socialAccounts.find((a) => a.id === n.social_account_id);
            return (
              <button
                key={n.id}
                onClick={() => {
                  void commitSave();
                  setSelectedId(n.id);
                }}
                className="w-full text-left px-2.5 py-2 rounded-xl border transition-all cursor-pointer"
                style={{
                  backgroundColor: active ? "var(--accent-soft)" : "transparent",
                  borderColor: active ? "var(--accent-border)" : "transparent",
                }}
              >
                <div className="flex items-center gap-1.5">
                  {n.pinned && <Pin className="w-3 h-3 text-amber-400 shrink-0" />}
                  <span className="text-xs font-medium truncate flex-1">{n.title}</span>
                </div>
                <div className="flex items-center gap-2 mt-0.5 text-[10px]" style={{ color: "var(--text-muted)" }}>
                  <span className="truncate flex-1">{n.content_md.replace(/[#*`]/g, "").slice(0, 42)}</span>
                  {linkedSocial && (
                    <span className="shrink-0 font-mono" style={{ color: linkedSocial.color }}>
                      {linkedSocial.platform}
                    </span>
                  )}
                </div>
              </button>
            );
          })}
        </div>
      </div>

      {/* Editor Pane */}
      <div className="flex-1 flex flex-col min-w-0 min-h-0">
        {activeNote ? (
          <>
            <div
              className="px-5 pt-4 pb-3 border-b space-y-2.5"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <AutoGrowTextarea
                value={title}
                minRows={1}
                maxHeight={140}
                submitOnEnter
                onChange={(e) => setTitle(e.target.value)}
                onBlur={() => void commitSave()}
                onEnterSubmit={() => void commitSave()}
                placeholder="Untitled draft..."
                className="w-full bg-transparent text-lg font-semibold leading-snug outline-none"
                style={{ color: "var(--text-primary)" }}
              />
              <div className="flex flex-wrap items-center gap-1.5">
                <select
                  value={activeNote.social_account_id ?? ""}
                  onChange={async (e) => {
                    await api.updateNote({
                      id: activeNote.id,
                      social_account_id: e.target.value || null,
                    });
                    await refreshProductivity();
                  }}
                  className="text-[11px] rounded-lg border px-2 py-1 outline-none"
                  style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                  title="Link draft to social space"
                >
                  <option value="">No Social Link</option>
                  {socialAccounts.map((a) => (
                    <option key={a.id} value={a.id}>
                      {a.name}
                    </option>
                  ))}
                </select>
                {!compact && (
                  <select
                    value={activeNote.task_id ?? ""}
                    onChange={async (e) => {
                      await api.updateNote({
                        id: activeNote.id,
                        task_id: e.target.value || null,
                      });
                      await refreshProductivity();
                    }}
                    className="text-[11px] rounded-lg border px-2 py-1 outline-none max-w-[160px]"
                    style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                    title="Link note to task"
                  >
                    <option value="">No Task Link</option>
                    {tasks.slice(0, 20).map((t) => (
                      <option key={t.id} value={t.id}>
                        {t.title}
                      </option>
                    ))}
                  </select>
                )}
                <button
                  onClick={() => {
                    void api.copyTextToClipboard(content);
                    pushToast("Copied draft to clipboard", "success");
                  }}
                  className="p-1.5 rounded-lg border hover:bg-white/5 cursor-pointer"
                  style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                  title="Copy Markdown draft"
                >
                  <Copy className="w-3.5 h-3.5" />
                </button>
                {!compact && (
                  <>
                    <button
                      type="button"
                      onClick={() =>
                        void handoffToTask({
                          title: title.trim() || activeNote.title,
                          notesMd: content,
                          socialAccountId: activeNote.social_account_id,
                          horizon: "today",
                        })
                      }
                      className="p-1.5 rounded-lg border hover:bg-white/5 cursor-pointer"
                      style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                      title="Convert note into Today Task"
                    >
                      <ListPlus className="w-3.5 h-3.5 text-emerald-400" />
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        void handoffToStoryboard({
                          title: title.trim() || activeNote.title,
                          body: content,
                          cardType: "note",
                        })
                      }
                      className="p-1.5 rounded-lg border hover:bg-white/5 cursor-pointer"
                      style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                      title="Pin note onto active Storyboard"
                    >
                      <Layers className="w-3.5 h-3.5 text-cyan-400" />
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        const linkedAcc = activeNote.social_account_id
                          ? socialAccounts.find((a) => a.id === activeNote.social_account_id)
                          : null;
                        void handoffToCaptionDraft({
                          title: title.trim() || activeNote.title,
                          platform: linkedAcc?.platform || "tiktok",
                          socialAccountId: activeNote.social_account_id,
                          hook: title.trim() || activeNote.title,
                          caption: content,
                        });
                      }}
                      className="p-1.5 rounded-lg border hover:bg-white/5 cursor-pointer"
                      style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                      title="Send note to Caption Vault"
                    >
                      <FilePenLine className="w-3.5 h-3.5 text-pink-400" />
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        launchAiPrompt(
                          `Turn my Scratchpad note "${title.trim() || activeNote.title}" into an actionable plan, tasks, or social script:\n\n${content}`
                        )
                      }
                      className="p-1.5 rounded-lg border hover:bg-white/5 cursor-pointer"
                      style={{ borderColor: "var(--border-subtle)", color: "var(--accent-hover)" }}
                      title="Send note to AI Studio"
                    >
                      <Brain className="w-3.5 h-3.5" />
                    </button>
                    {activeNote.social_account_id && (
                      <button
                        type="button"
                        onClick={() =>
                          void openSocialSplitView({
                            accountId: activeNote.social_account_id,
                            splitMode: "notes",
                          })
                        }
                        className="p-1.5 rounded-lg border hover:bg-emerald-500/15 cursor-pointer"
                        style={{ borderColor: "rgba(16,185,129,0.4)", color: "#34D399" }}
                        title="Open linked Social Space beside Scratchpad"
                      >
                        <ExternalLink className="w-3.5 h-3.5" />
                      </button>
                    )}
                  </>
                )}
                <button
                  onClick={async () => {
                    await api.updateNote({ id: activeNote.id, pinned: !activeNote.pinned });
                    await refreshProductivity();
                  }}
                  className="p-1.5 rounded-lg border hover:bg-white/5 cursor-pointer"
                  style={{
                    borderColor: "var(--border-subtle)",
                    color: activeNote.pinned ? "#F59E0B" : "var(--text-muted)",
                  }}
                  title="Pin note"
                >
                  <Pin className="w-3.5 h-3.5" />
                </button>
                <button
                  onClick={() => setPreview(!preview)}
                  className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[11px] cursor-pointer"
                  style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                >
                  {preview ? <PenLine className="w-3 h-3" /> : <Eye className="w-3 h-3" />}
                  {preview ? "Edit" : "Preview"}
                </button>
                <button
                  onClick={async () => {
                    await api.deleteNote(activeNote.id);
                    await refreshProductivity();
                    setSelectedId(null);
                    pushToast("Deleted note", "info");
                  }}
                  className="p-1.5 rounded-lg hover:bg-rose-500/15 hover:text-rose-400 cursor-pointer"
                  style={{ color: "var(--text-muted)" }}
                >
                  <Trash2 className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>

            {preview ? (
              <div className="flex-1 overflow-y-auto p-6 space-y-1.5 selectable">
                {renderMarkdownPreview(content)}
              </div>
            ) : (
              <textarea
                value={content}
                onChange={(e) => setContent(e.target.value)}
                onBlur={() => void commitSave()}
                placeholder="Write Markdown notes, TikTok scripts, X threads, or meeting summaries..."
                className="flex-1 w-full bg-transparent p-6 text-[13.5px] font-mono leading-relaxed outline-none resize-none"
                style={{ color: "var(--text-primary)" }}
              />
            )}
          </>
        ) : (
          <div className="flex-1 flex flex-col items-center justify-center gap-3 text-xs" style={{ color: "var(--text-muted)" }}>
            <Globe className="w-8 h-8 opacity-30" />
            <span>No notes yet. Create your first content draft or scratchpad.</span>
            <button
              onClick={() => void handleNew()}
              className="px-3.5 py-1.5 rounded-xl text-white font-medium cursor-pointer"
              style={{ backgroundColor: "var(--accent)" }}
            >
              Create Note
            </button>
          </div>
        )}
      </div>

      {!compact && (
        <SynapseMargin
          query={`${title} ${content.slice(0, 260)}`}
          excludeSourceId={activeNote?.id}
          onInsert={(snippet) => {
            if (!activeNote) return;
            const next = `${content}${content.endsWith("\n") || !content ? "" : "\n\n"}${snippet}`;
            setContent(next);
            void api
              .updateNote({ id: activeNote.id, title: title.trim() || "Untitled", content_md: next })
              .then(() => refreshProductivity());
            pushToast("Inserted semantic memory into note", "success");
          }}
        />
      )}
    </div>
  );
};
