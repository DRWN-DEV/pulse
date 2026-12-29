import React, { useEffect, useState } from "react";
import {
  Brain,
  CalendarPlus,
  Check,
  Copy,
  ExternalLink,
  FilePenLine,
  Hash,
  Plus,
  Sparkles,
  Trash2,
} from "lucide-react";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type { DraftChecklistItem } from "../../types";
import { AutoGrowTextarea } from "../common/AutoGrowTextarea";
import { SynapseMargin } from "../common/SynapseMargin";

const HASHTAG_PACKS: { label: string; tags: string[] }[] = [
  { label: "Creator Tech", tags: ["#buildinpublic", "#indiedev", "#rustlang", "#productivity", "#devtools"] },
  { label: "Viral Short-Form", tags: ["#fyp", "#tech", "#workflow", "#creator", "#setup"] },
  { label: "AI & MCP", tags: ["#AI", "#MCP", "#automation", "#agents", "#futureofwork"] },
];

const PLATFORM_LIMITS: Record<string, number> = {
  x: 280,
  threads: 500,
  tiktok: 2200,
  instagram: 2200,
  youtube: 5000,
  linkedin: 3000,
};

export const ContentDraftsView: React.FC<{
  compact?: boolean;
  filterPlatform?: string;
  filterAccountId?: string;
  accountName?: string;
}> = ({
  compact,
  filterPlatform,
  filterAccountId,
  accountName,
}) => {
  const {
    contentDrafts,
    activeDraftId,
    setActiveDraftId,
    socialAccounts,
    refreshStudio,
    pushToast,
    openSocialSplitView,
    handoffToTask,
    launchAiPrompt,
  } = usePulse();
  const [scopeMode, setScopeMode] = useState<"account" | "all">(filterAccountId ? "account" : "all");
  const visibleDrafts =
    filterAccountId && scopeMode === "account"
      ? contentDrafts.filter(
          (d) =>
            d.social_account_id === filterAccountId ||
            (!d.social_account_id && filterPlatform && d.platform.toLowerCase() === filterPlatform.toLowerCase())
        )
      : contentDrafts;
  const [selectedId, setSelectedId] = useState<string | null>(
    activeDraftId ?? visibleDrafts[0]?.id ?? null
  );
  const [title, setTitle] = useState("");
  const [platform, setPlatform] = useState(filterPlatform || "tiktok");
  const [status, setStatus] = useState<"idea" | "drafting" | "ready" | "posted">("drafting");
  const [hook, setHook] = useState("");
  const [caption, setCaption] = useState("");
  const [hashtags, setHashtags] = useState<string[]>([]);
  const [checklist, setChecklist] = useState<DraftChecklistItem[]>([]);
  const [newTag, setNewTag] = useState("");
  const [newCheck, setNewCheck] = useState("");

  const active = visibleDrafts.find((d) => d.id === selectedId) ?? visibleDrafts[0] ?? null;

  useEffect(() => {
    if (activeDraftId && visibleDrafts.some((d) => d.id === activeDraftId)) {
      setSelectedId(activeDraftId);
      setActiveDraftId(null);
    }
  }, [activeDraftId, visibleDrafts, setActiveDraftId]);

  useEffect(() => {
    if (active) {
      setSelectedId(active.id);
      setTitle(active.title);
      setPlatform(active.platform);
      setStatus(active.status);
      setHook(active.hook);
      setCaption(active.caption);
      setHashtags(active.hashtags);
      setChecklist(active.checklist);
    }
  }, [active?.id]);

  const saveDraft = async (overrides?: {
    hashtags?: string[];
    checklist?: DraftChecklistItem[];
    status?: string;
    platform?: string;
  }) => {
    if (!active) return;
    await api.upsertContentDraft({
      id: active.id,
      title: title.trim() || "Untitled Post",
      platform: overrides?.platform ?? platform,
      hook,
      caption,
      hashtags: overrides?.hashtags ?? hashtags,
      checklist: overrides?.checklist ?? checklist,
      status: overrides?.status ?? status,
    });
    await refreshStudio();
  };

  const createNew = async () => {
    const created = await api.upsertContentDraft({
      title: accountName ? `${accountName} Draft` : "New Viral Draft",
      platform: filterPlatform || "tiktok",
      social_account_id: filterAccountId ?? null,
      hook: "",
      caption: "",
      hashtags: ["#creator", "#workflow"],
      checklist: [
        { id: `ck-${Date.now()}-1`, label: "First 3s visual hook dialed", done: false },
        { id: `ck-${Date.now()}-2`, label: "Captions & CTA checked", done: false },
      ],
      status: "drafting",
    });
    await refreshStudio();
    setSelectedId(created.id);
  };

  const charLimit = PLATFORM_LIMITS[platform] ?? 2200;
  const fullCopy = `${hook ? `${hook}\n\n` : ""}${caption}${hashtags.length > 0 ? `\n\n${hashtags.join(" ")}` : ""}`;

  return (
    <div className={`h-full flex ${compact ? "flex-col" : "flex-row"} overflow-hidden`}>
      {/* Drafts List */}
      <div
        className={`${compact ? "h-36 border-b" : "w-64 border-r"} shrink-0 flex flex-col p-3`}
        style={{ backgroundColor: "var(--bg-rail)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex items-center justify-between mb-2 gap-1.5">
          <span className="text-xs font-semibold flex items-center gap-1.5 truncate">
            <FilePenLine className="w-3.5 h-3.5 text-rose-400 shrink-0" />
            <span className="truncate">
              {filterAccountId && scopeMode === "account" && accountName
                ? `${accountName} (${visibleDrafts.length})`
                : `Caption Vault (${visibleDrafts.length})`}
            </span>
          </span>
          <div className="flex items-center gap-1 shrink-0">
            {filterAccountId && (
              <button
                type="button"
                onClick={() => setScopeMode((s) => (s === "account" ? "all" : "account"))}
                className="px-1.5 py-0.5 rounded-md border text-[9.5px] font-mono cursor-pointer hover:bg-white/10"
                style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                title="Toggle between drafts for this account and all drafts"
              >
                {scopeMode === "account" ? "Account" : "All"}
              </button>
            )}
            <button
              onClick={() => void createNew()}
              className="flex items-center gap-1 px-2 py-1 rounded-lg text-[11px] font-semibold text-white cursor-pointer"
              style={{ backgroundColor: "var(--accent)" }}
            >
              <Plus className="w-3 h-3" /> Draft
            </button>
          </div>
        </div>

        <div className="flex-1 overflow-y-auto space-y-1">
          {visibleDrafts.map((d) => {
            const linkedAcc = d.social_account_id
              ? socialAccounts.find((a) => a.id === d.social_account_id)
              : null;
            return (
              <button
                key={d.id}
                onClick={() => {
                  void saveDraft();
                  setSelectedId(d.id);
                }}
                className="w-full text-left px-2.5 py-2 rounded-xl border transition-all cursor-pointer"
                style={{
                  backgroundColor: active?.id === d.id ? "var(--accent-soft)" : "transparent",
                  borderColor: active?.id === d.id ? "var(--accent-border)" : "transparent",
                }}
              >
                <div className="flex items-center justify-between gap-1.5">
                  <span className="text-xs font-medium truncate">{d.title}</span>
                  <span className="font-mono text-[9.5px] uppercase px-1.5 py-0.2 rounded bg-white/10 shrink-0">
                    {linkedAcc ? linkedAcc.account_label || linkedAcc.name : d.platform}
                  </span>
                </div>
                <div className="text-[10px] truncate mt-0.5 opacity-60">{d.hook || d.caption || "Empty draft..."}</div>
              </button>
            );
          })}
        </div>
      </div>

      {/* Active Draft Editor */}
      {active ? (
        <div className="flex-1 overflow-y-auto p-5 space-y-4 text-xs">
          <div className="space-y-2.5">
            <AutoGrowTextarea
              value={title}
              minRows={1}
              maxHeight={120}
              submitOnEnter
              onChange={(e) => setTitle(e.target.value)}
              onBlur={() => void saveDraft()}
              onEnterSubmit={() => void saveDraft()}
              placeholder="Draft title..."
              className="w-full text-base font-semibold leading-snug bg-transparent outline-none rounded-xl border border-transparent hover:border-[var(--border-subtle)] focus:border-[var(--accent-border)] focus:bg-[var(--bg-surface)] px-2 py-1.5 -mx-2 transition-colors"
              style={{ color: "var(--text-primary)" }}
            />
            <div className="flex flex-wrap items-center gap-2">
            <select
              value={platform}
              onChange={(e) => {
                setPlatform(e.target.value);
                void saveDraft({ platform: e.target.value });
              }}
              className="rounded-lg border px-2 py-1 text-[11px] outline-none"
              style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
            >
              <option value="tiktok">TikTok</option>
              <option value="x">X / Twitter</option>
              <option value="instagram">Instagram</option>
              <option value="youtube">YouTube</option>
              <option value="threads">Threads</option>
              <option value="linkedin">LinkedIn</option>
            </select>
            <select
              value={status}
              onChange={(e) => {
                const st = e.target.value as typeof status;
                setStatus(st);
                void saveDraft({ status: st });
              }}
              className="rounded-lg border px-2 py-1 text-[11px] outline-none"
              style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
            >
              <option value="idea">Idea</option>
              <option value="drafting">Drafting</option>
              <option value="ready">Ready to Post</option>
              <option value="posted">Posted ✓</option>
            </select>
            <button
              onClick={async () => {
                await api.copyTextToClipboard(fullCopy);
                pushToast("Copied full Hook + Caption + Hashtags!", "success");
              }}
              className="flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11px] font-semibold text-white cursor-pointer"
              style={{ backgroundColor: "var(--accent)" }}
            >
              <Copy className="w-3 h-3" /> Copy Post
            </button>
            {!compact && (
              <>
                <button
                  type="button"
                  onClick={async () => {
                    await saveDraft();
                    void openSocialSplitView({
                      accountId: active.social_account_id,
                      platform,
                      splitMode: "drafts",
                      copyText: fullCopy,
                    });
                  }}
                  className="flex items-center gap-1 px-2.5 py-1 rounded-lg border text-[11px] font-medium cursor-pointer hover:bg-emerald-500/15"
                  style={{
                    borderColor: "rgba(16,185,129,0.4)",
                    color: "#34D399",
                  }}
                  title="Copy caption & open the matching Social Space beside Caption Vault"
                >
                  <ExternalLink className="w-3 h-3" /> Publish Split-View
                </button>
                <button
                  type="button"
                  onClick={() => {
                    const matchedAcc =
                      (active.social_account_id
                        ? socialAccounts.find((a) => a.id === active.social_account_id)
                        : null) ??
                      socialAccounts.find((a) => a.platform.toLowerCase() === platform.toLowerCase());
                    void handoffToTask({
                      title: `Post [${platform.toUpperCase()}]: ${title.trim() || active.title}`,
                      notesMd: fullCopy,
                      socialAccountId: matchedAcc?.id ?? null,
                      horizon: "today",
                      tagNames: ["content", platform.toLowerCase()],
                    });
                  }}
                  className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[11px] cursor-pointer hover:bg-white/10"
                  style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                  title="Create a linked Today publishing task for this draft"
                >
                  <CalendarPlus className="w-3 h-3 text-cyan-400" /> Schedule
                </button>
                <button
                  type="button"
                  onClick={() =>
                    launchAiPrompt(
                      `Polish this ${platform.toUpperCase()} post draft (id: ${active.id}, title: "${title}"). Sharpen the 3-second opening hook, tighten the pacing, optimize hashtags, and save the improved version back to Caption Vault:\n\nHook: ${hook}\n\nCaption:\n${caption}\n\nHashtags: ${hashtags.join(" ")}`
                    )
                  }
                  className="p-1.5 rounded-lg border cursor-pointer hover:bg-indigo-500/15"
                  style={{ borderColor: "var(--border-subtle)", color: "var(--accent-hover)" }}
                  title="Polish hook & copy in AI Studio"
                >
                  <Brain className="w-3.5 h-3.5" />
                </button>
              </>
            )}
            <button
              onClick={async () => {
                await api.deleteContentDraft(active.id);
                await refreshStudio();
                setSelectedId(null);
              }}
              className="p-1.5 rounded-lg hover:bg-rose-500/15 hover:text-rose-400 cursor-pointer"
              style={{ color: "var(--text-muted)" }}
            >
              <Trash2 className="w-3.5 h-3.5" />
            </button>
            </div>
          </div>

          {/* Hook */}
          <label className="block space-y-1.5">
            <span className="text-[10.5px] uppercase tracking-wider flex items-center gap-1" style={{ color: "var(--text-muted)" }}>
              <Sparkles className="w-3 h-3 text-amber-400" /> Opening Hook (First 3 Seconds / Line 1)
            </span>
            <AutoGrowTextarea
              value={hook}
              minRows={2}
              maxHeight={160}
              onChange={(e) => setHook(e.target.value)}
              onBlur={() => void saveDraft()}
              placeholder="Write a scroll-stopping hook..."
              className="w-full rounded-xl border px-3.5 py-2.5 text-[13px] leading-relaxed outline-none focus:border-[var(--accent-border)]"
              style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
            />
          </label>

          {/* Caption Body + Live Platform Character Meter */}
          <label className="block space-y-1.5">
            <div className="flex items-center justify-between">
              <span className="text-[10.5px] uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
                Caption / Thread Body
              </span>
              <span
                className="font-mono text-[10.5px]"
                style={{ color: fullCopy.length > charLimit ? "#FB7185" : "var(--text-muted)" }}
              >
                {fullCopy.length} / {charLimit} chars
              </span>
            </div>
            <textarea
              value={caption}
              onChange={(e) => setCaption(e.target.value)}
              onBlur={() => void saveDraft()}
              rows={compact ? 8 : 12}
              placeholder="Draft caption, story beat, or thread copy..."
              className="w-full min-h-[200px] rounded-xl border p-3.5 text-[13px] leading-relaxed outline-none resize-y focus:border-[var(--accent-border)]"
              style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
            />
          </label>

          {/* Hashtag Packs & Tags */}
          <div className="space-y-2">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="text-[10.5px] uppercase tracking-wider flex items-center gap-1" style={{ color: "var(--text-muted)" }}>
                <Hash className="w-3 h-3" /> Hashtag Set
              </span>
              <div className="flex flex-wrap gap-1">
                {HASHTAG_PACKS.map((pk) => (
                  <button
                    key={pk.label}
                    onClick={() => {
                      const next = Array.from(new Set([...hashtags, ...pk.tags]));
                      setHashtags(next);
                      void saveDraft({ hashtags: next });
                    }}
                    className="px-2 py-0.5 rounded-md border text-[10px] cursor-pointer hover:bg-white/10"
                    style={{ borderColor: "var(--border-subtle)", color: "var(--accent-hover)" }}
                  >
                    + {pk.label}
                  </button>
                ))}
              </div>
            </div>
            <div className="flex flex-wrap gap-1.5">
              {hashtags.map((tg) => (
                <span
                  key={tg}
                  className="flex items-center gap-1 px-2 py-0.5 rounded-lg bg-indigo-500/20 text-indigo-300 font-mono text-[11px]"
                >
                  {tg}
                  <button
                    onClick={() => {
                      const next = hashtags.filter((x) => x !== tg);
                      setHashtags(next);
                      void saveDraft({ hashtags: next });
                    }}
                    className="opacity-60 hover:opacity-100 cursor-pointer"
                  >
                    ×
                  </button>
                </span>
              ))}
              <input
                value={newTag}
                onChange={(e) => setNewTag(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && newTag.trim()) {
                    e.preventDefault();
                    const cleaned = newTag.trim().startsWith("#") ? newTag.trim() : `#${newTag.trim()}`;
                    const next = Array.from(new Set([...hashtags, cleaned]));
                    setHashtags(next);
                    setNewTag("");
                    void saveDraft({ hashtags: next });
                  }
                }}
                placeholder="+ #tag"
                className="w-24 px-2 py-0.5 rounded-lg border bg-transparent font-mono text-[11px] outline-none"
                style={{ borderColor: "var(--border-subtle)" }}
              />
            </div>
          </div>

          {/* Pre-Publish Checklist */}
          <div className="space-y-1.5">
            <span className="text-[10.5px] uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
              Posting Checklist ({checklist.filter((c) => c.done).length}/{checklist.length})
            </span>
            <div className="space-y-1">
              {checklist.map((ck) => (
                <button
                  key={ck.id}
                  onClick={() => {
                    const next = checklist.map((x) => (x.id === ck.id ? { ...x, done: !x.done } : x));
                    setChecklist(next);
                    void saveDraft({ checklist: next });
                  }}
                  className="w-full flex items-center gap-2 px-2.5 py-1.5 rounded-lg border text-left cursor-pointer"
                  style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                >
                  <span
                    className="w-4 h-4 rounded border flex items-center justify-center shrink-0"
                    style={{
                      backgroundColor: ck.done ? "#10B981" : "transparent",
                      borderColor: ck.done ? "#10B981" : "var(--border-strong)",
                    }}
                  >
                    {ck.done && <Check className="w-2.5 h-2.5 text-white" strokeWidth={3} />}
                  </span>
                  <span className={ck.done ? "line-through opacity-50" : ""}>{ck.label}</span>
                </button>
              ))}
              <input
                value={newCheck}
                onChange={(e) => setNewCheck(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && newCheck.trim()) {
                    e.preventDefault();
                    const next = [...checklist, { id: `ck-${Date.now()}`, label: newCheck.trim(), done: false }];
                    setChecklist(next);
                    setNewCheck("");
                    void saveDraft({ checklist: next });
                  }
                }}
                placeholder="+ Add checklist step & press Enter..."
                className="w-full px-2.5 py-1.5 rounded-lg border bg-transparent text-xs outline-none"
                style={{ borderColor: "var(--border-subtle)" }}
              />
            </div>
          </div>
        </div>
      ) : (
        <div className="flex-1 flex flex-col items-center justify-center gap-2 text-xs opacity-60">
          <span>No drafts yet.</span>
          <button
            onClick={() => void createNew()}
            className="px-3 py-1.5 rounded-xl text-white font-semibold cursor-pointer"
            style={{ backgroundColor: "var(--accent)" }}
          >
            Create First Draft
          </button>
        </div>
      )}

      {!compact && (
        <SynapseMargin
          query={`${title} ${hook} ${caption.slice(0, 220)}`}
          excludeSourceId={active?.id}
          onInsert={(snippet) => {
            if (!active) return;
            const nextCaption = `${caption}${caption ? "\n\n" : ""}${snippet}`;
            setCaption(nextCaption);
            void api
              .upsertContentDraft({
                id: active.id,
                title: title.trim() || "Untitled Post",
                platform,
                hook,
                caption: nextCaption,
                hashtags,
                checklist,
                status,
              })
              .then(() => refreshStudio());
            pushToast("Inserted related memory into caption draft", "success");
          }}
        />
      )}
    </div>
  );
};
