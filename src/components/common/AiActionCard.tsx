import React, { useState } from "react";
import {
  ArrowRight,
  Calendar,
  Check,
  CheckCircle2,
  Clapperboard,
  Copy,
  Cpu,
  FilePenLine,
  FileText,
  FlaskConical,
  Globe,
  ListChecks,
  LocateFixed,
  Lock,
  Play,
  Shield,
  Sparkles,
  Target,
  Trash2,
  Workflow,
  X,
} from "lucide-react";
import { formatShortDate, formatTimeHHMM } from "../../lib/dates";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type { Automation, AutomationActionCard, AutomationRun, Task } from "../../types";

interface AiActionCardProps {
  card: AutomationActionCard;
  onDismiss?: () => void;
  onApplied?: (auto: Automation) => void;
}

const LANE_CHIP: Record<string, { label: string; color: string; bg: string }> = {
  native_local: { label: "LOCAL", color: "#34D399", bg: "rgba(16,185,129,0.15)" },
  local_gpu: { label: "LOCAL AI", color: "#C084FC", bg: "rgba(168,85,247,0.16)" },
  external_cloud: { label: "CLOUD / MCP", color: "#38BDF8", bg: "rgba(56,189,248,0.15)" },
};

export function extractActionCard(result: unknown): AutomationActionCard | null {
  if (!result || typeof result !== "object") return null;
  const obj = result as Record<string, unknown>;
  const card = obj.action_card;
  if (!card || typeof card !== "object") return null;
  const c = card as Record<string, unknown>;
  const resolvedName =
    typeof c.name === "string" ? c.name : typeof c.title === "string" ? c.title : null;
  if (typeof c.kind !== "string" || !resolvedName) return null;
  const rawSteps = Array.isArray(c.steps) ? c.steps : [];
  const normalizedSteps = rawSteps.map((s) => {
    const rec = (s && typeof s === "object" ? s : {}) as Record<string, unknown>;
    return {
      id: String(rec.id ?? "step"),
      title: String(rec.title ?? rec.label ?? rec.node_type ?? "Step"),
      action_type: String(rec.action_type ?? rec.node_type ?? "notify"),
      lane: String(rec.lane ?? "native_local"),
    };
  });
  return {
    ...(c as unknown as AutomationActionCard),
    name: resolvedName,
    trigger:
      (c.trigger as Record<string, unknown> | undefined) ??
      (typeof c.trigger_type === "string" ? { type: c.trigger_type } : undefined),
    steps: normalizedSteps,
  };
}

export function extractMcpUiResource(
  result: unknown
): { resourceUri: string; title?: string } | null {
  if (!result || typeof result !== "object") return null;
  const obj = result as Record<string, unknown>;
  const meta = obj._meta as Record<string, unknown> | undefined;
  const uiMeta = meta?.ui as Record<string, unknown> | undefined;
  if (typeof uiMeta?.resourceUri === "string" && uiMeta.resourceUri.startsWith("ui://")) {
    return {
      resourceUri: uiMeta.resourceUri,
      title: typeof uiMeta.title === "string" ? uiMeta.title : undefined,
    };
  }
  if (typeof obj.resourceUri === "string" && obj.resourceUri.startsWith("ui://")) {
    return { resourceUri: obj.resourceUri };
  }
  const content = obj.content;
  if (Array.isArray(content)) {
    for (const item of content) {
      if (item && typeof item === "object") {
        const rec = item as Record<string, unknown>;
        const res = rec.resource as Record<string, unknown> | undefined;
        if (typeof res?.uri === "string" && res.uri.startsWith("ui://")) {
          return { resourceUri: res.uri };
        }
      }
    }
  }
  return null;
}

export const AiActionCard: React.FC<AiActionCardProps> = ({ card, onDismiss, onApplied }) => {
  const {
    refreshAutomations,
    refreshProductivity,
    refreshStudio,
    setSection,
    openCalendarOnDate,
    pinpointTask,
    setActiveBoardId,
    setSelectedAutomationId,
    setSplitViewMode,
    selectSocialAccount,
    socialAccounts,
    tasks: liveTasks,
    toggleTaskDone,
    startFocusTimer,
    toggleFocusShield,
    focusShield,
    pushToast,
  } = usePulse();

  const [savedId, setSavedId] = useState<string | null>(card.automation_id ?? null);
  const [busy, setBusy] = useState<"idle" | "apply" | "dry" | "sync">("idle");
  const [dryRunResult, setDryRunResult] = useState<AutomationRun | null>(null);
  const [dismissed, setDismissed] = useState(false);

  if (dismissed) return null;

  // =========================================================================
  // 1. CAPTION DRAFT CREATED CARD (Copy, Open Caption Vault, Open Social Split)
  // =========================================================================
  if (card.kind === "caption_draft_created" && card.draft) {
    const d = card.draft;
    const tags = Array.isArray(d.hashtags)
      ? d.hashtags.map((h) => (h.startsWith("#") ? h : `#${h}`))
      : [];
    const fullPost = `${d.hook ? `${d.hook}\n\n` : ""}${d.caption || ""}${
      tags.length > 0 ? `\n\n${tags.join(" ")}` : ""
    }`.trim();
    const matchedSocial =
      socialAccounts.find((a) => a.platform.toLowerCase() === (d.platform || "").toLowerCase()) ??
      socialAccounts[0];

    return (
      <div
        className="mt-2 rounded-2xl border p-3 space-y-2.5 max-w-xl"
        style={{ backgroundColor: "var(--bg-surface)", borderColor: "rgba(244,63,94,0.35)" }}
      >
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2 min-w-0">
            <span className="w-7 h-7 rounded-xl bg-rose-500/15 text-rose-400 flex items-center justify-center shrink-0">
              <FilePenLine className="w-4 h-4" />
            </span>
            <div className="min-w-0">
              <div className="flex items-center gap-1.5">
                <span className="text-xs font-semibold truncate">{d.title}</span>
                <span className="text-[9.5px] font-mono uppercase px-1.5 py-0.5 rounded bg-rose-500/15 text-rose-300">
                  {d.platform || "social"}
                </span>
              </div>
              <div className="text-[10.5px] opacity-60">Saved to Caption Vault</div>
            </div>
          </div>
        </div>

        {d.hook && (
          <div
            className="rounded-xl border px-2.5 py-2 text-xs"
            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
          >
            <div className="text-[9.5px] font-mono uppercase text-amber-400 mb-0.5">Hook</div>
            <div className="font-medium">{d.hook}</div>
          </div>
        )}

        {d.caption && (
          <div className="text-[11.5px] leading-relaxed opacity-85 line-clamp-4 whitespace-pre-wrap">
            {d.caption}
          </div>
        )}

        {tags.length > 0 && (
          <div className="flex flex-wrap gap-1">
            {tags.slice(0, 8).map((t) => (
              <span
                key={t}
                className="text-[10px] font-mono px-1.5 py-0.5 rounded bg-indigo-500/15 text-indigo-300"
              >
                {t}
              </span>
            ))}
          </div>
        )}

        <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
          <button
            type="button"
            onClick={async () => {
              await api.copyTextToClipboard(fullPost);
              pushToast("Copied Hook + Caption + Hashtags!", "success");
            }}
            className="flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11px] font-semibold text-white cursor-pointer"
            style={{ backgroundColor: "var(--accent)" }}
          >
            <Copy className="w-3 h-3" /> Copy Post
          </button>
          <button
            type="button"
            onClick={() => setSection("drafts")}
            className="flex items-center gap-1 px-2.5 py-1 rounded-lg border text-[11px] cursor-pointer hover:bg-white/10"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-primary)" }}
          >
            Open Caption Vault <ArrowRight className="w-3 h-3" />
          </button>
          {matchedSocial && (
            <button
              type="button"
              onClick={() => {
                setSplitViewMode("drafts");
                selectSocialAccount(matchedSocial.id);
              }}
              className="flex items-center gap-1 px-2.5 py-1 rounded-lg border text-[11px] cursor-pointer hover:bg-white/10"
              style={{ borderColor: "var(--border-subtle)", color: "#22D3EE" }}
            >
              <Globe className="w-3 h-3" /> Split-View ({matchedSocial.name})
            </button>
          )}
        </div>
      </div>
    );
  }

  // =========================================================================
  // 2. TASKS / SCHEDULE CREATED CARD (Interactive Checkboxes + Start Focus!)
  // =========================================================================
  if (card.kind === "tasks_created") {
    const items = Array.isArray(card.tasks) ? card.tasks : [];
    if (items.length === 0) return null;
    const targetDate =
      card.date ?? items[0]?.scheduled_date ?? items[0]?.due_date ?? null;
    const secondarySection =
      card.horizon === "today"
        ? { label: "Open Today", section: "today" as const }
        : card.horizon === "week"
          ? { label: "Open Week", section: "week" as const }
          : null;

    return (
      <div
        className="mt-2 rounded-2xl border p-3 space-y-2.5 max-w-xl"
        style={{ backgroundColor: "var(--bg-surface)", borderColor: "rgba(99,102,241,0.35)" }}
      >
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2 min-w-0">
            <span className="w-7 h-7 rounded-xl bg-indigo-500/15 text-indigo-400 flex items-center justify-center shrink-0">
              <Calendar className="w-4 h-4" />
            </span>
            <div className="min-w-0">
              <div className="text-xs font-semibold truncate">{card.name}</div>
              <div className="text-[10.5px] opacity-60">
                {items.length} task(s) live in SQLite
                {targetDate ? ` · ${formatShortDate(targetDate)} (${targetDate})` : ""}
              </div>
            </div>
          </div>
          <div className="flex items-center gap-1.5 shrink-0">
            {secondarySection && (
              <button
                type="button"
                onClick={() => setSection(secondarySection.section)}
                className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[10.5px] cursor-pointer hover:bg-white/10"
                style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
              >
                {secondarySection.label}
              </button>
            )}
            <button
              type="button"
              onClick={() => openCalendarOnDate(targetDate)}
              className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[10.5px] cursor-pointer hover:bg-white/10"
              style={{ borderColor: "var(--border-subtle)", color: "var(--accent-hover)" }}
            >
              Open Calendar <ArrowRight className="w-3 h-3" />
            </button>
          </div>
        </div>

        <div className="space-y-1">
          {items.slice(0, 8).map((t) => {
            const live: Task = liveTasks.find((x) => x.id === t.id) ?? t;
            const done = live.status === "done";
            const startHHMM = formatTimeHHMM(live.time_block_start);
            const endHHMM = formatTimeHHMM(live.time_block_end);
            return (
              <div
                key={live.id}
                className="flex items-center gap-2 px-2.5 py-1.5 rounded-xl border text-xs"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
              >
                <button
                  type="button"
                  onClick={() => void toggleTaskDone(live)}
                  className="w-4 h-4 rounded border flex items-center justify-center shrink-0 cursor-pointer"
                  style={{
                    backgroundColor: done ? "#10B981" : "transparent",
                    borderColor: done ? "#10B981" : "var(--border-strong)",
                  }}
                  title="Toggle complete"
                >
                  {done && <Check className="w-2.5 h-2.5 text-white" strokeWidth={3} />}
                </button>
                <span className={`flex-1 truncate ${done ? "line-through opacity-50" : ""}`}>
                  {live.title}
                </span>
                {startHHMM && (
                  <span className="font-mono text-[10px] px-1.5 py-0.5 rounded bg-indigo-500/15 text-indigo-300 shrink-0">
                    {startHHMM}
                    {endHHMM ? `–${endHHMM}` : ""}
                  </span>
                )}
                <button
                  type="button"
                  onClick={() => pinpointTask(live, { view: "month" })}
                  className="p-1 rounded-md hover:bg-white/10 text-cyan-400 cursor-pointer shrink-0"
                  title="Pinpoint & spotlight this reminder on Calendar"
                >
                  <LocateFixed className="w-3 h-3" />
                </button>
                {!done && (
                  <button
                    type="button"
                    onClick={() => {
                      startFocusTimer({
                        taskId: live.id,
                        mode: "pomodoro",
                        mins: live.effort_mins || 25,
                      });
                      pushToast(`Started focus timer on "${live.title}"`, "success");
                    }}
                    className="p-1 rounded-md hover:bg-white/10 text-emerald-400 cursor-pointer shrink-0"
                    title="Start Focus Timer on this task"
                  >
                    <Play className="w-3 h-3" />
                  </button>
                )}
              </div>
            );
          })}
        </div>
      </div>
    );
  }

  // =========================================================================
  // 2B. BULK TASKS CLEARED / UPDATED CARD
  // =========================================================================
  if (card.kind === "tasks_bulk_updated") {
    const affectedTitles = Array.isArray(card.affected_titles) ? card.affected_titles : [];
    const affectedCount = card.affected_count ?? affectedTitles.length;
    const isDelete = card.action === "delete" || card.action === "archive";
    return (
      <div
        className="mt-2 rounded-2xl border p-3 space-y-2.5 max-w-xl"
        style={{
          backgroundColor: "var(--bg-surface)",
          borderColor: isDelete ? "rgba(244,63,94,0.38)" : "rgba(16,185,129,0.38)",
        }}
      >
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2 min-w-0">
            <span
              className={`w-7 h-7 rounded-xl flex items-center justify-center shrink-0 ${
                isDelete ? "bg-rose-500/15 text-rose-400" : "bg-emerald-500/15 text-emerald-400"
              }`}
            >
              {isDelete ? <Trash2 className="w-4 h-4" /> : <CheckCircle2 className="w-4 h-4" />}
            </span>
            <div className="min-w-0">
              <div className="text-xs font-semibold truncate">{card.name}</div>
              <div className="text-[10.5px] opacity-65 font-mono">
                {affectedCount} task(s) updated live in SQLite
                {typeof card.remaining_open === "number"
                  ? ` · ${card.remaining_open} open remaining`
                  : ""}
              </div>
            </div>
          </div>
          <div className="flex items-center gap-1.5 shrink-0">
            <button
              type="button"
              onClick={() => setSection("today")}
              className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[10.5px] cursor-pointer hover:bg-white/10"
              style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
            >
              Today
            </button>
            <button
              type="button"
              onClick={() => openCalendarOnDate(null)}
              className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[10.5px] cursor-pointer hover:bg-white/10"
              style={{ borderColor: "var(--border-subtle)", color: "var(--accent-hover)" }}
            >
              Calendar <ArrowRight className="w-3 h-3" />
            </button>
          </div>
        </div>

        {affectedTitles.length > 0 && (
          <div className="flex flex-wrap gap-1.5">
            {affectedTitles.slice(0, 12).map((title, idx) => (
              <span
                key={`${title}-${idx}`}
                className={`px-2 py-0.5 rounded-lg border text-[10.5px] truncate max-w-[200px] ${
                  isDelete ? "line-through opacity-70" : ""
                }`}
                style={{
                  backgroundColor: "var(--bg-canvas)",
                  borderColor: "var(--border-subtle)",
                }}
              >
                {title}
              </span>
            ))}
            {affectedTitles.length > 12 && (
              <span className="text-[10.5px] font-mono opacity-60 px-1.5 py-0.5">
                +{affectedTitles.length - 12} more
              </span>
            )}
          </div>
        )}
      </div>
    );
  }

  // =========================================================================
  // 3. STORYBOARD CREATED CARD (Open Canvas + Sync Beats to Today Tasks!)
  // =========================================================================
  if (card.kind === "storyboard_created" && card.board_id) {
    const scenes = card.scenes ?? [];
    return (
      <div
        className="mt-2 rounded-2xl border p-3 space-y-2.5 max-w-xl"
        style={{ backgroundColor: "var(--bg-surface)", borderColor: "rgba(6,182,212,0.38)" }}
      >
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2 min-w-0">
            <span className="w-7 h-7 rounded-xl bg-cyan-500/15 text-cyan-400 flex items-center justify-center shrink-0">
              <Clapperboard className="w-4 h-4" />
            </span>
            <div className="min-w-0">
              <div className="flex items-center gap-1.5">
                <span className="text-xs font-semibold truncate">{card.name}</span>
                {card.aspect_ratio && (
                  <span className="text-[9.5px] font-mono px-1.5 py-0.5 rounded bg-cyan-500/15 text-cyan-300">
                    {card.aspect_ratio}
                  </span>
                )}
              </div>
              <div className="text-[10.5px] opacity-60 font-mono">
                {scenes.length} scene(s) · {card.edges_count ?? 0} flow arrow(s) ·{" "}
                {(card.total_secs ?? 0).toFixed(1)}s runtime
              </div>
            </div>
          </div>
        </div>

        {scenes.length > 0 && (
          <div className="flex flex-wrap gap-1.5">
            {scenes.slice(0, 10).map((sc, i) => (
              <span
                key={sc.id}
                className="px-2 py-1 rounded-lg border text-[10.5px] flex items-center gap-1"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
              >
                <span className="font-mono text-cyan-400">#{i + 1}</span>
                <span className="truncate max-w-[150px]">{sc.title}</span>
                <span className="font-mono text-[9.5px] opacity-55">{sc.duration_secs}s</span>
              </span>
            ))}
          </div>
        )}

        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={() => {
              if (card.board_id) {
                setActiveBoardId(card.board_id);
                void refreshStudio(card.board_id);
              }
              setSection("storyboard");
            }}
            className="flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11px] font-semibold text-white cursor-pointer"
            style={{ backgroundColor: "var(--accent)" }}
          >
            Open Storyboard Canvas <ArrowRight className="w-3 h-3" />
          </button>
          <button
            type="button"
            disabled={busy === "sync"}
            onClick={async () => {
              if (!card.board_id) return;
              setBusy("sync");
              try {
                const created = await api.syncStoryboardToTasks(card.board_id, "today");
                await refreshProductivity();
                pushToast(`Synced ${created.length} storyboard beat(s) to Today`, "success");
              } finally {
                setBusy("idle");
              }
            }}
            className="flex items-center gap-1 px-2.5 py-1 rounded-lg border text-[11px] cursor-pointer hover:bg-white/10 disabled:opacity-50"
            style={{ borderColor: "var(--border-subtle)", color: "#34D399" }}
          >
            <ListChecks className="w-3 h-3" /> Sync Beats to Today
          </button>
        </div>
      </div>
    );
  }

  // =========================================================================
  // 4. FOCUS SESSION / SHIELD CARD
  // =========================================================================
  if (card.kind === "focus_controlled") {
    return (
      <div
        className="mt-2 rounded-2xl border p-3 flex items-center justify-between gap-3 max-w-xl"
        style={{ backgroundColor: "var(--bg-surface)", borderColor: "rgba(16,185,129,0.38)" }}
      >
        <div className="flex items-center gap-2 min-w-0">
          <span className="w-7 h-7 rounded-xl bg-emerald-500/15 text-emerald-400 flex items-center justify-center shrink-0">
            <Shield className="w-4 h-4" />
          </span>
          <div className="min-w-0">
            <div className="text-xs font-semibold truncate">{card.name}</div>
            <div className="text-[10.5px] opacity-65">
              Focus Shield: {focusShield ? "ACTIVE" : "OFF"}
            </div>
          </div>
        </div>
        <div className="flex items-center gap-1.5 shrink-0">
          <button
            type="button"
            onClick={() => void toggleFocusShield()}
            className="px-2.5 py-1 rounded-lg border text-[11px] cursor-pointer hover:bg-white/10"
            style={{ borderColor: "var(--border-subtle)", color: "#34D399" }}
          >
            {focusShield ? "Disable Shield" : "Enable Shield"}
          </button>
          <button
            type="button"
            onClick={() => setSection("today")}
            className="px-2.5 py-1 rounded-lg text-[11px] font-semibold text-white cursor-pointer"
            style={{ backgroundColor: "var(--accent)" }}
          >
            Open Today
          </button>
        </div>
      </div>
    );
  }

  // =========================================================================
  // 5. NOTE / GOAL CREATED CARDS
  // =========================================================================
  if (card.kind === "note_created" || card.kind === "goal_created") {
    const isNote = card.kind === "note_created";
    return (
      <div
        className="mt-2 rounded-2xl border p-3 space-y-2 max-w-xl"
        style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-strong)" }}
      >
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2 min-w-0">
            <span
              className="w-7 h-7 rounded-xl flex items-center justify-center shrink-0"
              style={{ backgroundColor: "var(--accent-soft)", color: "var(--accent-hover)" }}
            >
              {isNote ? <FileText className="w-4 h-4" /> : <Target className="w-4 h-4" />}
            </span>
            <div className="min-w-0">
              <div className="text-xs font-semibold truncate">{card.name}</div>
              <div className="text-[10.5px] opacity-60">
                {isNote
                  ? "Saved to Scratchpad & indexed into Semantic Memory"
                  : `OKR Goal (${card.horizon ?? "quarterly"})`}
              </div>
            </div>
          </div>
          <button
            type="button"
            onClick={() => setSection(isNote ? "notes" : "goals")}
            className="flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11px] font-semibold text-white cursor-pointer shrink-0"
            style={{ backgroundColor: "var(--accent)" }}
          >
            Open {isNote ? "Scratchpad" : "Goals"} <ArrowRight className="w-3 h-3" />
          </button>
        </div>
        {card.preview && (
          <div className="text-[11px] opacity-75 line-clamp-3 whitespace-pre-wrap">
            {card.preview}
          </div>
        )}
      </div>
    );
  }

  // =========================================================================
  // 6. AUTOMATION PROPOSAL / SAVED / RUN RESULT CARDS
  // =========================================================================
  const isProposal = card.kind === "automation_proposal" && !savedId;
  const triggerType = String(card.trigger?.type ?? "manual");

  const handleApply = async (openBuilder: boolean): Promise<string | null> => {
    if (savedId) {
      if (openBuilder) {
        setSelectedAutomationId(savedId);
        setSection("automations");
      }
      return savedId;
    }
    if (!card.spec) return null;
    setBusy("apply");
    try {
      const saved = await api.applyAutomationSpec(card.spec, openBuilder);
      setSavedId(saved.id);
      await refreshAutomations();
      onApplied?.(saved);
      pushToast(`Applied automation "${saved.name}"`, "success");
      if (openBuilder) {
        setSelectedAutomationId(saved.id);
        setSection("automations");
      }
      return saved.id;
    } catch (e) {
      pushToast(`Failed applying automation: ${String(e)}`, "error");
      return null;
    } finally {
      setBusy("idle");
    }
  };

  const handleDryRun = async () => {
    setBusy("dry");
    try {
      let targetId = savedId;
      if (!targetId && card.spec) {
        const saved = await api.applyAutomationSpec(card.spec, false);
        targetId = saved.id;
        setSavedId(saved.id);
        await refreshAutomations();
        onApplied?.(saved);
      }
      if (!targetId) {
        pushToast("No automation ID available to dry-run", "warning");
        return;
      }
      const run = await api.runAutomation(targetId, { source: "copilot_dry_run" }, true);
      setDryRunResult(run);
      await refreshAutomations();
      pushToast(
        `Dry-run ${run.status}: ${run.steps_log.length} step(s) in ${run.duration_ms}ms`,
        run.status === "failed" ? "error" : "success"
      );
    } catch (e) {
      pushToast(`Dry-run failed: ${String(e)}`, "error");
    } finally {
      setBusy("idle");
    }
  };

  return (
    <div
      className="mt-2 rounded-2xl border p-3 space-y-2.5 max-w-xl"
      style={{
        backgroundColor: "var(--bg-surface)",
        borderColor: isProposal ? "var(--accent-border)" : "var(--border-strong)",
      }}
    >
      {/* Top Row */}
      <div className="flex items-start justify-between gap-2">
        <div className="flex items-center gap-2 min-w-0">
          <span
            className="w-7 h-7 rounded-xl flex items-center justify-center shrink-0"
            style={{ backgroundColor: "var(--accent-soft)", color: "var(--accent-hover)" }}
          >
            {card.kind === "automation_run_result" ? (
              <CheckCircle2 className="w-4 h-4 text-emerald-400" />
            ) : (
              <Workflow className="w-4 h-4" />
            )}
          </span>
          <div className="min-w-0">
            <div className="flex items-center gap-1.5 flex-wrap">
              <span className="text-xs font-semibold truncate">{card.name}</span>
              <span
                className="text-[9.5px] font-mono px-1.5 py-0.5 rounded"
                style={{
                  backgroundColor: isProposal
                    ? "rgba(99,102,241,0.18)"
                    : "rgba(16,185,129,0.16)",
                  color: isProposal ? "#A5B4FC" : "#34D399",
                }}
              >
                {isProposal
                  ? "PROPOSAL"
                  : card.kind === "automation_run_result"
                    ? `${card.dry_run ? "DRY-RUN" : "RUN"} · ${card.status ?? "ok"}`
                    : "SAVED"}
              </span>
              {card.strict_local && (
                <span className="text-[9.5px] font-mono px-1.5 py-0.5 rounded bg-emerald-500/15 text-emerald-300 flex items-center gap-0.5">
                  <Lock className="w-2.5 h-2.5" /> Strict Local
                </span>
              )}
            </div>
            {card.description && (
              <div className="text-[11px] opacity-65 truncate">{card.description}</div>
            )}
          </div>
        </div>

        <button
          type="button"
          onClick={() => {
            setDismissed(true);
            onDismiss?.();
          }}
          className="p-1 rounded-lg hover:bg-white/10 cursor-pointer opacity-55 hover:opacity-100 shrink-0"
          title="Dismiss card"
        >
          <X className="w-3.5 h-3.5" />
        </button>
      </div>

      {/* Trigger + Steps Preview */}
      {card.steps && card.steps.length > 0 && (
        <div className="space-y-1">
          <div className="text-[10px] font-mono opacity-60 flex items-center gap-1.5">
            <Sparkles className="w-2.5 h-2.5 text-amber-400" />
            <span>WHEN: {triggerType}</span>
            <span>·</span>
            <span>{card.steps.length} step(s)</span>
          </div>
          <div className="flex flex-wrap gap-1.5">
            {card.steps.map((s, idx) => {
              const lane = LANE_CHIP[s.lane] ?? {
                label: s.lane,
                color: "#94A3B8",
                bg: "rgba(148,163,184,0.15)",
              };
              return (
                <div
                  key={`${s.id}-${idx}`}
                  className="px-2 py-1 rounded-lg border text-[10.5px] flex items-center gap-1.5"
                  style={{
                    backgroundColor: "var(--bg-canvas)",
                    borderColor: "var(--border-subtle)",
                  }}
                >
                  <span className="font-mono opacity-50">{idx + 1}.</span>
                  <span className="font-medium">{s.title}</span>
                  <span
                    className="text-[9px] font-mono font-semibold px-1 py-0.5 rounded"
                    style={{ backgroundColor: lane.bg, color: lane.color }}
                  >
                    {lane.label}
                  </span>
                </div>
              );
            })}
          </div>
        </div>
      )}

      {/* Dry-Run Inline Result */}
      {dryRunResult && (
        <div
          className="rounded-xl border p-2 text-[10.5px] font-mono space-y-1"
          style={{
            backgroundColor: "var(--bg-canvas)",
            borderColor:
              dryRunResult.status === "failed"
                ? "rgba(244,63,94,0.4)"
                : "rgba(16,185,129,0.35)",
          }}
        >
          <div className="flex items-center justify-between">
            <span
              className={
                dryRunResult.status === "failed" ? "text-rose-400" : "text-emerald-400"
              }
            >
              Dry-Run {dryRunResult.status.toUpperCase()} ({dryRunResult.duration_ms}ms)
            </span>
            <span className="opacity-60">{dryRunResult.steps_log.length} step(s)</span>
          </div>
          {dryRunResult.steps_log.map((st, idx) => (
            <div key={idx} className="flex items-center justify-between gap-2 opacity-80">
              <span className="truncate">
                {idx + 1}. {st.label}
              </span>
              <span className="shrink-0">
                {st.status} · {st.duration_ms}ms
              </span>
            </div>
          ))}
        </div>
      )}

      {/* Interactive Action Bar */}
      <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
        {isProposal && card.spec && (
          <button
            type="button"
            disabled={busy !== "idle"}
            onClick={() => void handleApply(true)}
            className="flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11px] font-semibold text-white cursor-pointer disabled:opacity-50"
            style={{ backgroundColor: "var(--accent)" }}
          >
            <Check className="w-3 h-3" />
            {busy === "apply" ? "Applying..." : "Approve & Apply"}
          </button>
        )}

        {(savedId || card.spec) && (
          <button
            type="button"
            disabled={busy !== "idle"}
            onClick={() => void handleDryRun()}
            className="flex items-center gap-1 px-2.5 py-1 rounded-lg border text-[11px] font-medium cursor-pointer hover:bg-white/10 disabled:opacity-50"
            style={{ borderColor: "var(--border-subtle)", color: "#34D399" }}
          >
            <FlaskConical className="w-3 h-3" />
            {busy === "dry" ? "Running..." : "Dry-Run"}
          </button>
        )}

        {(savedId || card.spec) && (
          <button
            type="button"
            disabled={busy !== "idle"}
            onClick={() => void handleApply(true)}
            className="flex items-center gap-1 px-2.5 py-1 rounded-lg border text-[11px] font-medium cursor-pointer hover:bg-white/10 disabled:opacity-50"
            style={{ borderColor: "var(--border-subtle)", color: "var(--accent-hover)" }}
          >
            {savedId ? <Cpu className="w-3 h-3" /> : <Globe className="w-3 h-3" />}
            Open in Builder
          </button>
        )}

        {isProposal && (
          <button
            type="button"
            onClick={() => {
              setDismissed(true);
              onDismiss?.();
            }}
            className="ml-auto px-2 py-1 rounded-lg text-[11px] opacity-60 hover:opacity-100 cursor-pointer"
          >
            Cancel
          </button>
        )}
      </div>
    </div>
  );
};
