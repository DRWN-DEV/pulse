import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  Activity,
  ArrowRight,
  Brain,
  Calendar,
  Check,
  Clapperboard,
  ClipboardList,
  Cpu,
  Download,
  Eye,
  FilePenLine,
  FolderPlus,
  Gauge,
  History,
  MessageSquare,
  Play,
  Plus,
  RefreshCw,
  Rocket,
  Search,
  Send,
  Settings,
  Shield,
  Sparkles,
  Square,
  Sun,
  Trash2,
  Wrench,
  X,
  Zap,
} from "lucide-react";
import { backdropVariants, modalVariants, springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import {
  AiActionCard,
  extractActionCard,
  extractMcpUiResource,
} from "../common/AiActionCard";
import { AutoGrowTextarea } from "../common/AutoGrowTextarea";
import { MarkdownRenderer } from "../common/MarkdownRenderer";
import { SandboxedWidgetFrame } from "../common/SandboxedWidgetFrame";
import type {
  ActionLedgerEntry,
  AiChatMessage,
  AiChatSession,
  AiToolCallTrace,
  AppSection,
  HfModelSearchHit,
  HfRepoGgufFile,
  LlmEnginePhaseEvent,
  LlmStreamChunkEvent,
  LlmStreamDoneEvent,
  LocalLlmDownloadProgress,
  LocalLlmModel,
} from "../../types";
import { AiTelemetryCockpit } from "./AiTelemetryCockpit";

const WELCOME_MESSAGE: AiChatMessage = {
  role: "assistant",
  content:
    "Pulse Autonomous AI OS ready. Load any local GGUF model (4B to 70B+ on NVIDIA, AMD, Intel, or CPU) or switch to **Gemini / Claude / ChatGPT / OpenRouter** above — I can read your live tasks, goals, storyboards, captions, automations, and clipboard and **execute interactive actions across Pulse**:\n- Build time-blocked schedules for any date (e.g. *\"Make a schedule for January 8\"*)\n- Generate or delete **Storyboards with auto-wired Flow Connectors**\n- Stage **Caption Vault** hooks & open Social Spaces in Split-View for 1-click publish\n- Pin live `@Today`, `@Storyboard`, `@Captions`, `@Clipboard`, or `@Automations` chips below for instant 1-pass execution",
  timestamp: new Date().toISOString(),
};

const CONTEXT_PIN_CHIPS = [
  { token: "@Today", label: "@Today Tasks" },
  { token: "@Storyboard", label: "@Storyboard" },
  { token: "@Captions", label: "@Captions" },
  { token: "@Clipboard", label: "@Clipboard" },
  { token: "@Automations", label: "@Automations" },
  { token: "@Goals", label: "@Goals" },
  { token: "@Notes", label: "@Notes" },
] as const;

const SMART_PROMPTS = [
  "What do I have to do today?",
  "Make me a time-blocked schedule for January 8",
  "Draft a launch post for TikTok and save it to Caption Vault",
  "Build a 4-scene 9:16 TikTok storyboard with flow connectors for my product launch",
];

const AUTOPILOT_PLAYBOOKS = [
  {
    id: "pb-morning",
    title: "Morning CEO Brief",
    subtitle: "Prioritize + time-block today",
    color: "#6366F1",
    icon: "sun",
    prompt:
      "Review my overdue tasks, today's tasks, and goals (@Today @Goals). Then call pulse_create_schedule to create a realistic, high-impact time-blocked schedule for today around my top priorities and summarize the plan.",
  },
  {
    id: "pb-overdue",
    title: "Rescue Overdue Stack",
    subtitle: "Rollover & auto-block late tasks",
    color: "#F43F5E",
    icon: "calendar",
    prompt:
      "Inspect all my overdue tasks and call pulse_reschedule_overdue to cleanly reschedule them to today with auto_time_block enabled starting at 10:00, then explain the recovery order.",
  },
  {
    id: "pb-storyboard",
    title: "Idea → Storyboard + Captions",
    subtitle: "5 scenes + Flow Arrows + Draft",
    color: "#06B6D4",
    icon: "clapperboard",
    prompt:
      "Generate a punchy 5-scene 9:16 launch reel Storyboard about my current top project/goal using pulse_generate_storyboard (with creative transition_label flow connectors between every scene), AND save a matching TikTok caption with hooks, hashtags, and pre-post checklist using pulse_create_content_draft.",
  },
  {
    id: "pb-clipboard",
    title: "Clipboard → Action Plan",
    subtitle: "Convert copied links & notes",
    color: "#F59E0B",
    icon: "clipboard",
    prompt:
      "Read my recent @Clipboard items, summarize what I copied, and convert any actionable items into structured Pulse tasks or a clean Markdown note.",
  },
  {
    id: "pb-deepwork",
    title: "Launch 50m Deep Work",
    subtitle: "Timer + Focus Shield + Audio",
    color: "#10B981",
    icon: "shield",
    prompt:
      "Pick my single highest-leverage unfinished task from @Today and immediately call pulse_control_focus to start a 50-minute pomodoro timer attached to that task with focus_shield=true and ambience=true. Give me a crisp 3-step execution checklist for the next 50 minutes.",
  },
  {
    id: "pb-eod",
    title: "EOD Reflection & Tomorrow",
    subtitle: "Log reflection + plan tomorrow",
    color: "#A855F7",
    icon: "sparkles",
    prompt:
      "Review my @Today tasks and @Goals. Save a crisp End-of-Day Reflection note via pulse_create_note, and build a focused morning schedule for tomorrow via pulse_create_schedule.",
  },
] as const;

function extractResultDate(result: unknown): string | null {
  if (!result || typeof result !== "object") return null;
  const r = result as Record<string, unknown>;
  const direct = r.date ?? r.scheduled_date ?? r.due_date;
  if (typeof direct === "string" && /^\d{4}-\d{2}-\d{2}/.test(direct)) {
    return direct.slice(0, 10);
  }
  const taskObj = r.task as Record<string, unknown> | undefined;
  const taskDate = taskObj?.scheduled_date ?? taskObj?.due_date;
  if (typeof taskDate === "string" && /^\d{4}-\d{2}-\d{2}/.test(taskDate)) {
    return taskDate.slice(0, 10);
  }
  const arr = r.tasks;
  if (Array.isArray(arr) && arr.length > 0 && arr[0] && typeof arr[0] === "object") {
    const first = arr[0] as Record<string, unknown>;
    const firstDate = first.scheduled_date ?? first.due_date;
    if (typeof firstDate === "string" && /^\d{4}-\d{2}-\d{2}/.test(firstDate)) {
      return firstDate.slice(0, 10);
    }
  }
  return null;
}

function toolJumpTarget(
  toolName: string,
  result?: unknown
): { label: string; section: AppSection; date?: string | null } | null {
  const resDate = extractResultDate(result);
  switch (toolName) {
    case "pulse_generate_storyboard":
    case "pulse_create_storyboard_card":
      return { label: "Open Storyboard", section: "storyboard" };
    case "pulse_create_schedule":
    case "pulse_reschedule_overdue":
      return { label: "Open Calendar", section: "month", date: resDate };
    case "pulse_create_content_draft":
      return { label: "Open Caption Vault", section: "drafts" };
    case "pulse_create_task":
    case "pulse_update_task":
      if (resDate) {
        return { label: "Open Calendar", section: "month", date: resDate };
      }
      return { label: "Open Today", section: "today" };
    case "pulse_complete_task":
    case "pulse_control_focus":
    case "pulse_sync_storyboard_tasks":
      return { label: "Open Today", section: "today" };
    case "pulse_create_goal":
      return { label: "Open Goals", section: "goals" };
    case "pulse_create_note":
      return { label: "Open Notes", section: "notes" };
    case "build_or_edit_automation":
    case "test_and_control_automation":
    case "pulse_run_automation":
      return { label: "Open Automations", section: "automations" };
    default:
      return null;
  }
}

function fmtBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return "—";
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(2)} GB`;
  return `${(bytes / 1e6).toFixed(0)} MB`;
}

function fmtEta(secs: number): string {
  if (!secs || secs <= 0) return "";
  if (secs < 60) return `${secs}s left`;
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return `${m}m ${s}s left`;
}

export interface LocalLlmViewProps {
  modelsOnly?: boolean;
  onModelLoaded?: () => void;
}

export const LocalLlmView: React.FC<LocalLlmViewProps> = ({
  modelsOnly = false,
  onModelLoaded,
}) => {
  const {
    localLlmStatus,
    localLlmModels,
    pendingAiPrompt,
    clearPendingAiPrompt,
    setSection,
    openCalendarOnDate,
    refreshLocalLlm,
    refreshProductivity,
    refreshStudio,
    tasks,
    mcpServers,
    mcpTools,
    settings,
    updateSettings,
    setSettingsOpen,
    pushToast,
  } = usePulse();

  const [tab, setTab] = useState<"chat" | "models">(modelsOnly ? "models" : "chat");
  const [downloads, setDownloads] = useState<Record<string, LocalLlmDownloadProgress>>({});
  const [startingModelId, setStartingModelId] = useState<string | null>(null);
  const [installingBackend, setInstallingBackend] = useState<string | null>(null);

  // Persistent Chat Sessions + Playbooks + Context Preview
  const [sessions, setSessions] = useState<AiChatSession[]>([]);
  const [activeSessionId, setActiveSessionId] = useState<string | null>(null);
  const [showHistory, setShowHistory] = useState(false);
  const [showPlaybooks, setShowPlaybooks] = useState(true);
  const [contextPreview, setContextPreview] = useState<string | null>(null);
  const [showLedger, setShowLedger] = useState(false);
  const [ledgerEntries, setLedgerEntries] = useState<ActionLedgerEntry[]>([]);

  // Streaming Chat state
  const [messages, setMessages] = useState<AiChatMessage[]>([WELCOME_MESSAGE]);
  const messagesRef = useRef(messages);
  messagesRef.current = messages;
  const activeSessionIdRef = useRef(activeSessionId);
  activeSessionIdRef.current = activeSessionId;
  const [input, setInput] = useState("");
  const [streaming, setStreaming] = useState(false);
  const [streamText, setStreamText] = useState("");
  const [streamReasoning, setStreamReasoning] = useState("");
  const [streamTools, setStreamTools] = useState<AiToolCallTrace[]>([]);
  const [livePhase, setLivePhase] = useState<LlmEnginePhaseEvent | null>(null);
  const [streamStats, setStreamStats] = useState<{
    ttft_ms: number;
    tok_per_sec: number;
    tokens: number;
    prompt_tokens_est?: number;
    ctx_size?: number;
  } | null>(null);
  const [boostingVram, setBoostingVram] = useState(false);
  const [pinnedContextTokens, setPinnedContextTokens] = useState<string[]>([]);
  const [fastMode, setFastMode] = useState(true);
  const [enableMcp, setEnableMcp] = useState(true);
  const activeReqIdRef = useRef<string | null>(null);
  const chatScrollRef = useRef<HTMLDivElement>(null);

  // HuggingFace Search & Custom GGUF Browser state
  const [hfQuery, setHfQuery] = useState("");
  const [hfSearching, setHfSearching] = useState(false);
  const [hfHits, setHfHits] = useState<HfModelSearchHit[]>([]);
  const [selectedRepo, setSelectedRepo] = useState<string | null>(null);
  const [repoFiles, setRepoFiles] = useState<HfRepoGgufFile[]>([]);
  const [loadingRepoFiles, setLoadingRepoFiles] = useState(false);
  const [importPath, setImportPath] = useState("");

  // Sync fastMode from persisted config
  useEffect(() => {
    if (localLlmStatus?.config) {
      setFastMode(localLlmStatus.config.fast_mode);
    }
  }, [localLlmStatus?.config?.fast_mode]);

  const persistSession = useCallback(async (nextMessages: AiChatMessage[], sessionId: string | null) => {
    const firstUser = nextMessages.find((m) => m.role === "user");
    if (!firstUser) return;
    const title = firstUser.content.replace(/\s+/g, " ").trim().slice(0, 44) || "AI Session";
    try {
      const saved = await api.saveAiSession(sessionId, title, nextMessages);
      setActiveSessionId(saved.id);
      const all = await api.listAiSessions();
      setSessions(all);
    } catch {
      // ignore non-critical persistence failure
    }
  }, []);

  // Load persisted AI chat threads & shared Overseer Action Ledger on mount
  useEffect(() => {
    void api.listAiSessions().then(setSessions).catch(() => {});
    void api.listActionLedger(30).then(setLedgerEntries).catch(() => {});
    const unsub = api.onEvent("pulse://action-ledger-updated", () => {
      void api.listActionLedger(30).then(setLedgerEntries).catch(() => {});
    });
    return () => {
      void unsub.then((fn) => fn());
    };
  }, []);

  // Refresh live GPU VRAM telemetry every 4s while viewing Local AI
  useEffect(() => {
    void refreshLocalLlm();
    const id = window.setInterval(() => void refreshLocalLlm(), 4000);
    return () => window.clearInterval(id);
  }, [refreshLocalLlm]);

  // Subscribe to real-time download progress + SSE token stream events
  useEffect(() => {
    const unsubs = [
      api.onEvent<LocalLlmDownloadProgress>("pulse://llm-download-progress", (p) => {
        setDownloads((prev) => {
          const next = { ...prev };
          if (p.status === "done" || p.status === "cancelled") {
            delete next[p.id];
          } else {
            next[p.id] = p;
          }
          return next;
        });
      }),
      api.onEvent<LlmStreamChunkEvent>("pulse://llm-stream-chunk", (ev) => {
        if (ev.request_id !== activeReqIdRef.current) return;
        if (ev.delta) setStreamText((prev) => prev + ev.delta);
        if (ev.reasoning_delta) setStreamReasoning((prev) => prev + ev.reasoning_delta);
        setStreamStats({
          ttft_ms: ev.ttft_ms,
          tok_per_sec: ev.tok_per_sec,
          tokens: ev.tokens,
        });
        chatScrollRef.current?.scrollTo({
          top: chatScrollRef.current.scrollHeight,
          behavior: "auto",
        });
      }),
      api.onEvent<{ request_id: string }>("pulse://llm-stream-reset", (ev) => {
        if (ev.request_id !== activeReqIdRef.current) return;
        setStreamText("");
        setStreamReasoning("");
      }),
      api.onEvent<LlmEnginePhaseEvent>("pulse://llm-engine-phase", (ev) => {
        if (ev.request_id && activeReqIdRef.current && ev.request_id !== activeReqIdRef.current) {
          return;
        }
        setLivePhase(ev.phase === "idle" ? null : ev);
      }),
      api.onEvent<{ request_id: string; trace: AiToolCallTrace }>(
        "pulse://llm-stream-tool",
        (ev) => {
          if (ev.request_id !== activeReqIdRef.current) return;
          setStreamTools((prev) => [...prev, ev.trace]);
          // Reset pre-tool preamble text so the post-tool answer streams cleanly
          setStreamText("");
          // Sync Tasks, Calendar, Studio & Automations live mid-stream the moment a tool executes!
          void refreshProductivity();
          void refreshStudio();
          chatScrollRef.current?.scrollTo({
            top: chatScrollRef.current.scrollHeight,
            behavior: "auto",
          });
        }
      ),
      api.onEvent<LlmStreamDoneEvent>("pulse://llm-stream-done", (ev) => {
        if (ev.request_id !== activeReqIdRef.current) return;
        activeReqIdRef.current = null;
        setStreaming(false);
        setStreamText("");
        setStreamReasoning("");
        setStreamTools([]);
        setLivePhase(null);
        if (ev.stats && ev.stats.tokens > 0) {
          setStreamStats(ev.stats);
        }
        const finalList = [...messagesRef.current, ev.message];
        setMessages(finalList);
        void persistSession(finalList, activeSessionIdRef.current);
        void refreshProductivity();
        void refreshStudio();
        window.setTimeout(() => {
          chatScrollRef.current?.scrollTo({
            top: chatScrollRef.current.scrollHeight,
            behavior: "smooth",
          });
        }, 30);
      }),
    ];
    return () => {
      unsubs.forEach((p) => p.then((fn) => fn()).catch(() => {}));
    };
  }, [persistSession, refreshProductivity, refreshStudio]);

  const hw = localLlmStatus?.hardware;
  const cfg = localLlmStatus?.config;
  const isReady = localLlmStatus?.state === "ready";
  const engineInstalled = localLlmStatus?.engine_installed ?? false;

  const openTodayCount = useMemo(
    () => tasks.filter((t) => t.horizon === "today" && t.status !== "done").length,
    [tasks]
  );

  const defaultModels = useMemo(
    () => localLlmModels.filter((m) => m.is_default),
    [localLlmModels]
  );
  const customModels = useMemo(
    () => localLlmModels.filter((m) => !m.is_default),
    [localLlmModels]
  );

  const handleInstallEngine = async (backend: string) => {
    setInstallingBackend(backend);
    try {
      await api.installLocalLlmEngine(backend);
      await refreshLocalLlm();
      pushToast(`Installed ${backend.toUpperCase()} llama.cpp GPU engine!`, "success");
    } catch (e) {
      pushToast(`Engine install failed: ${String(e)}`, "error");
    } finally {
      setInstallingBackend(null);
    }
  };

  const handleDownloadModel = async (model: LocalLlmModel) => {
    try {
      pushToast(`Downloading ${model.name} (${model.quant})...`, "info");
      await api.downloadLocalLlmModel(model.id);
      await refreshLocalLlm();
      pushToast(`Downloaded ${model.name}! Ready to load onto GPU.`, "success");
    } catch (e) {
      const msg = String(e);
      if (!msg.includes("cancelled")) {
        pushToast(`Download failed: ${msg}`, "error");
      }
      await refreshLocalLlm();
    }
  };

  const handleStartModel = async (model: LocalLlmModel) => {
    if (!engineInstalled) {
      pushToast("Install the GPU Engine first (CUDA 13.5 or Vulkan 30MB)", "warning");
      setTab("models");
      return;
    }
    setStartingModelId(model.id);
    try {
      const nextStatus = await api.startLocalLlmModel(model.id);
      await updateSettings({ ai_provider: "local", ai_model: model.name });
      await refreshLocalLlm();
      const accelNote = nextStatus?.spec_accelerator
        ? `${nextStatus.spec_accelerator} · Flash-Attn`
        : "Flash-Attn · KV Cache Reuse";
      pushToast(`Loaded ${model.name} on GPU (${accelNote})!`, "success");
      if (modelsOnly) {
        onModelLoaded?.();
      } else {
        setTab("chat");
      }
    } catch (e) {
      pushToast(`Failed starting model: ${String(e)}`, "error");
    } finally {
      setStartingModelId(null);
    }
  };

  const handleSearchHf = async (e?: React.FormEvent) => {
    e?.preventDefault();
    setHfSearching(true);
    setSelectedRepo(null);
    setRepoFiles([]);
    try {
      const hits = await api.searchHfGgufModels(hfQuery.trim() || "qwen3.5 9b gguf");
      setHfHits(hits);
    } catch (err) {
      pushToast(String(err), "error");
    } finally {
      setHfSearching(false);
    }
  };

  const handleInspectRepo = async (repoId: string) => {
    setSelectedRepo(repoId);
    setLoadingRepoFiles(true);
    try {
      const files = await api.listHfRepoGgufs(repoId);
      setRepoFiles(files);
    } catch (err) {
      pushToast(String(err), "error");
      setRepoFiles([]);
    } finally {
      setLoadingRepoFiles(false);
    }
  };

  const handleSendPrompt = useCallback(
    async (overrideText?: string) => {
      const raw = (overrideText ?? input).trim();
      if (!raw || streaming) return;
      const missingPins = pinnedContextTokens.filter(
        (tok) => !raw.toLowerCase().includes(tok.toLowerCase())
      );
      const content =
        missingPins.length > 0 && !overrideText
          ? `${missingPins.join(" ")} ${raw}`
          : raw;

      const userMsg: AiChatMessage = {
        role: "user",
        content,
        timestamp: new Date().toISOString(),
      };
      const nextHistory = [...messagesRef.current, userMsg];
      const reqId = `req-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
      activeReqIdRef.current = reqId;
      setShowPlaybooks(false);
      setMessages(nextHistory);
      setInput("");
      setStreaming(true);
      setStreamText("");
      setStreamReasoning("");
      setStreamTools([]);
      setLivePhase({
        request_id: reqId,
        phase: "assembling_context",
        detail: "Assembling 3-Layer Brain & live Pulse state...",
        round: 1,
        max_rounds: 6,
      });

      window.setTimeout(() => {
        chatScrollRef.current?.scrollTo({
          top: chatScrollRef.current.scrollHeight,
          behavior: "smooth",
        });
      }, 20);

      try {
        const resolvedMsg = await api.aiChatStream(nextHistory, enableMcp, {
          fastMode,
          requestId: reqId,
          providerOverride: settings.ai_provider,
          modelOverride: settings.ai_provider === "local" ? undefined : settings.ai_model,
        });
        // Belt-and-suspenders finish guard: never leave spinner stuck if an event was dropped
        if (activeReqIdRef.current === reqId) {
          activeReqIdRef.current = null;
          setStreaming(false);
          setStreamText("");
          setStreamReasoning("");
          setStreamTools([]);
          const finalList = [...messagesRef.current, resolvedMsg];
          setMessages(finalList);
          void persistSession(finalList, activeSessionIdRef.current);
          void refreshProductivity();
          void refreshStudio();
        }
      } catch (err) {
        if (activeReqIdRef.current === reqId) {
          activeReqIdRef.current = null;
          setStreaming(false);
          setStreamText("");
          setStreamReasoning("");
          setStreamTools([]);
          setMessages((prev) => [
            ...prev,
            {
              role: "assistant",
              content: `Error: ${String(err)}`,
              timestamp: new Date().toISOString(),
            },
          ]);
        }
      }
    },
    [enableMcp, fastMode, input, persistSession, pinnedContextTokens, refreshProductivity, refreshStudio, streaming]
  );

  // Auto-run any prompt dispatched from Ctrl+K Command Palette (skip in modelsOnly modal mode)
  useEffect(() => {
    if (modelsOnly || !pendingAiPrompt || streaming) return;
    const text = pendingAiPrompt;
    clearPendingAiPrompt();
    setTab("chat");
    void handleSendPrompt(text);
  }, [modelsOnly, pendingAiPrompt, streaming, clearPendingAiPrompt, handleSendPrompt]);

  const activeEngineDl =
    downloads["engine-cuda13"] ||
    downloads["engine-vulkan"] ||
    downloads["engine-cuda12"] ||
    downloads["engine-cpu"] ||
    downloads["engine-prism-cuda13"] ||
    downloads["engine-prism-cuda12"] ||
    downloads["engine-prism-vulkan"];

  const userVramGb = hw && hw.vram_total_mb > 0 ? hw.vram_total_mb / 1024 : 0;
  const getModelFitBadge = (vramEstGb: number) => {
    if (userVramGb <= 0) {
      return vramEstGb <= 6.5
        ? { label: `CPU Ready (~${vramEstGb.toFixed(1)} GB RAM)`, bg: "rgba(16,185,129,0.14)", color: "#34D399" }
        : { label: `High RAM (~${vramEstGb.toFixed(1)} GB)`, bg: "rgba(245,158,11,0.14)", color: "#FBBF24" };
    }
    if (vramEstGb <= userVramGb - 0.5) {
      return { label: `Fits GPU (~${vramEstGb.toFixed(1)} GB)`, bg: "rgba(16,185,129,0.15)", color: "#34D399" };
    }
    if (vramEstGb <= userVramGb + 0.4) {
      return { label: `Tight Fit (~${vramEstGb.toFixed(1)} GB)`, bg: "rgba(245,158,11,0.15)", color: "#FBBF24" };
    }
    return { label: `Hybrid GPU+RAM (~${vramEstGb.toFixed(1)} GB)`, bg: "rgba(139,92,246,0.15)", color: "#C4B5FD" };
  };

  return (
    <div className={`h-full flex flex-col overflow-hidden ${modelsOnly ? "px-5 py-4 gap-3.5" : "px-7 py-5 gap-4"}`}>
      {/* Header + GPU Telemetry Strip + Sub-Tabs */}
      {!modelsOnly && (
      <div className="flex flex-wrap items-center justify-between gap-3 shrink-0">
        <div>
          <h1 className="text-xl font-semibold tracking-tight flex items-center gap-2">
            <Brain className="w-5 h-5" style={{ color: "var(--accent)" }} />
            Local GPU AI Studio
            <span
              className="text-[10px] font-mono px-2 py-0.5 rounded-full border"
              style={{
                backgroundColor: isReady ? "rgba(16,185,129,0.16)" : "var(--bg-surface)",
                borderColor: isReady ? "rgba(16,185,129,0.4)" : "var(--border-subtle)",
                color: isReady ? "#34D399" : "var(--text-muted)",
              }}
            >
              {isReady
                ? `● LIVE · ${localLlmStatus?.active_model_name}`
                : localLlmStatus?.state === "starting"
                  ? "Loading into VRAM..."
                  : "Engine Idle"}
            </span>
          </h1>
          <p className="text-xs mt-0.5 flex flex-wrap items-center gap-2" style={{ color: "var(--text-muted)" }}>
            <span>
              {hw ? `${hw.gpu_name}` : "Probing GPU..."}
              {hw?.cuda_version ? ` · CUDA ${hw.cuda_version}` : ""}
            </span>
            {hw && hw.vram_total_mb > 0 && (
              <span className="font-mono text-[11px] text-cyan-400">
                VRAM {(hw.vram_free_mb / 1024).toFixed(1)} GB free /{" "}
                {(hw.vram_total_mb / 1024).toFixed(1)} GB
                {hw.temperature_c !== null ? ` · ${hw.temperature_c}°C` : ""}
              </span>
            )}
          </p>
        </div>

        {/* Shared-Element Sub-Tabs (Clean 2-Tab Studio + Universal Engine Settings Shortcut) */}
        <div className="flex items-center gap-2">
          <div
            className="flex items-center p-1 rounded-xl border gap-1"
            style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
          >
            {(
              [
                { id: "chat", label: "Task AI Chat", icon: <MessageSquare className="w-3.5 h-3.5" /> },
                {
                  id: "models",
                  label: `Models & Hub (${localLlmModels.filter((m) => m.downloaded).length}/${localLlmModels.length})`,
                  icon: <Download className="w-3.5 h-3.5" />,
                },
              ] as const
            ).map((t) => {
              const active = tab === t.id;
              return (
                <button
                  key={t.id}
                  onClick={() => setTab(t.id)}
                  className="relative flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium cursor-pointer transition-colors"
                  style={{ color: active ? "var(--accent-hover)" : "var(--text-secondary)" }}
                >
                  {active && (
                    <motion.span
                      layoutId="llm-tab-pill"
                      transition={springs.pill}
                      className="absolute inset-0 rounded-lg"
                      style={{ backgroundColor: "var(--accent-soft)" }}
                    />
                  )}
                  <span className="relative z-10 flex items-center gap-1.5">
                    {t.icon}
                    {t.label}
                  </span>
                </button>
              );
            })}
          </div>
          <button
            type="button"
            onClick={() => setSettingsOpen(true)}
            className="flex items-center gap-1.5 px-2.5 py-2 rounded-xl border text-xs font-medium cursor-pointer hover:bg-white/10 transition-colors"
            style={{
              backgroundColor: "var(--bg-surface)",
              borderColor: "var(--border-subtle)",
              color: "var(--text-secondary)",
            }}
            title="Configure Cloud API Keys, Local Engine Backend, Context Window & Hardware Runtime"
          >
            <Settings className="w-3.5 h-3.5" />
            <span className="hidden sm:inline">Engine &amp; APIs</span>
          </button>
        </div>
      </div>
      )}

      {/* Live GPU Engine Setup / Quick Action Bar */}
      {(!engineInstalled || activeEngineDl) && (
        <div
          className="rounded-2xl border p-3.5 flex flex-wrap items-center justify-between gap-3 shrink-0 aurora-rim"
          style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--accent-border)" }}
        >
          <div className="space-y-0.5">
            <div className="text-xs font-semibold flex items-center gap-1.5">
              <Zap className="w-3.5 h-3.5 text-amber-400" />
              Step 1: Install Native `llama.cpp` GPU Inference Engine
            </div>
            <p className="text-[11px]" style={{ color: "var(--text-muted)" }}>
              {activeEngineDl
                ? `${activeEngineDl.name} — ${activeEngineDl.percent.toFixed(1)}% · ${activeEngineDl.speed_mbps} MB/s ${fmtEta(activeEngineDl.eta_secs)}`
                : "Runs locally with Flash Attention 2, KV Cache quantization, and automatic hardware sizing on any NVIDIA, AMD, Intel, or CPU setup."}
            </p>
            {activeEngineDl && (
              <div className="w-72 h-1.5 rounded-full overflow-hidden mt-1.5" style={{ backgroundColor: "var(--bg-hover)" }}>
                <div
                  className="h-full rounded-full transition-all"
                  style={{ width: `${activeEngineDl.percent}%`, backgroundColor: "var(--accent)" }}
                />
              </div>
            )}
          </div>

          <div className="flex items-center gap-2">
            {activeEngineDl ? (
              <button
                onClick={() => void api.cancelLocalLlmDownload(activeEngineDl.id)}
                className="px-3 py-1.5 rounded-xl border text-xs text-rose-400 cursor-pointer hover:bg-rose-500/15"
                style={{ borderColor: "rgba(244,63,94,0.35)" }}
              >
                Cancel
              </button>
            ) : (
              <>
                <button
                  disabled={installingBackend !== null}
                  onClick={() => void handleInstallEngine("vulkan")}
                  className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl border text-xs font-medium cursor-pointer hover:bg-white/10"
                  style={{ borderColor: "var(--border-strong)" }}
                  title="Only 30 MB download — universal GPU acceleration on NVIDIA, AMD Radeon, or Intel Arc/Iris"
                >
                  <Zap className="w-3.5 h-3.5 text-cyan-400" />
                  Install Vulkan GPU (Universal · 30 MB)
                </button>
                {hw?.vendor === "nvidia" ? (
                  <button
                    disabled={installingBackend !== null}
                    onClick={() =>
                      void handleInstallEngine(hw.recommended_backend === "cuda12" ? "cuda12" : "cuda13")
                    }
                    className="flex items-center gap-1.5 px-3.5 py-1.5 rounded-xl text-xs font-semibold text-white cursor-pointer"
                    style={{ backgroundColor: "var(--accent)" }}
                    title="Native NVIDIA CUDA Tensor Core Flash-Attention + MMQ kernels"
                  >
                    <Cpu className="w-3.5 h-3.5" />
                    Install {hw.recommended_backend === "cuda12" ? "NVIDIA CUDA 12.4" : "NVIDIA CUDA 13.5"} (Max Speed)
                  </button>
                ) : (
                  <button
                    disabled={installingBackend !== null}
                    onClick={() => void handleInstallEngine("cpu")}
                    className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl border text-xs font-medium cursor-pointer hover:bg-white/10"
                    style={{ borderColor: "var(--border-strong)" }}
                    title="Pure CPU fallback (20 MB) for machines without a supported GPU"
                  >
                    <Cpu className="w-3.5 h-3.5" />
                    Install CPU Engine (20 MB)
                  </button>
                )}
              </>
            )}
          </div>
        </div>
      )}

      {/* TAB 1: AUTONOMOUS WORKFLOW CHAT, PLAYBOOKS & PERSISTENT SESSIONS */}
      {tab === "chat" && (
        <div className="flex-1 min-h-0 flex gap-3 overflow-hidden">
          {/* Persistent SQLite Chat History Sidebar */}
          <AnimatePresence initial={false}>
            {showHistory && (
              <motion.div
                key="ai-history-panel"
                initial={{ width: 0, opacity: 0 }}
                animate={{ width: 224, opacity: 1 }}
                exit={{ width: 0, opacity: 0 }}
                transition={springs.panel}
                className="shrink-0 overflow-hidden"
              >
                <div
                  className="w-[224px] h-full rounded-2xl border p-2.5 flex flex-col gap-2"
                  style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                >
                  <button
                    onClick={() => {
                      setActiveSessionId(null);
                      setMessages([WELCOME_MESSAGE]);
                      setShowPlaybooks(true);
                    }}
                    className="w-full flex items-center justify-center gap-1.5 py-2 rounded-xl text-xs font-semibold text-white cursor-pointer"
                    style={{ backgroundColor: "var(--accent)" }}
                  >
                    <Plus className="w-3.5 h-3.5" /> New Chat
                  </button>
                  <div className="flex-1 overflow-y-auto space-y-1 pr-0.5">
                    {sessions.length === 0 ? (
                      <div className="text-[11px] opacity-55 text-center py-6">
                        Chats save automatically to SQLite.
                      </div>
                    ) : (
                      sessions.map((s) => (
                        <div
                          key={s.id}
                          className="group flex items-center gap-1 rounded-xl border px-2 py-1.5 text-xs cursor-pointer transition-colors"
                          style={{
                            backgroundColor:
                              activeSessionId === s.id ? "var(--accent-soft)" : "var(--bg-canvas)",
                            borderColor:
                              activeSessionId === s.id ? "var(--accent-border)" : "var(--border-subtle)",
                          }}
                          onClick={() => {
                            setActiveSessionId(s.id);
                            setMessages(s.messages.length > 0 ? s.messages : [WELCOME_MESSAGE]);
                            setShowPlaybooks(false);
                          }}
                        >
                          <span className="flex-1 truncate font-medium">{s.title}</span>
                          <button
                            onClick={async (e) => {
                              e.stopPropagation();
                              await api.deleteAiSession(s.id);
                              setSessions((prev) => prev.filter((x) => x.id !== s.id));
                              if (activeSessionId === s.id) {
                                setActiveSessionId(null);
                                setMessages([WELCOME_MESSAGE]);
                              }
                            }}
                            className="opacity-0 group-hover:opacity-80 hover:text-rose-400 p-0.5 cursor-pointer"
                          >
                            <Trash2 className="w-3 h-3" />
                          </button>
                        </div>
                      ))
                    )}
                  </div>
                </div>
              </motion.div>
            )}
          </AnimatePresence>

          <div className="flex-1 min-w-0 min-h-0 flex flex-col gap-3">
            {/* Active Model + Controls Strip */}
            <div
              className="rounded-2xl border px-3.5 py-2 flex flex-wrap items-center justify-between gap-2 text-xs shrink-0"
              style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
            >
              <div className="flex flex-wrap items-center gap-2">
                <button
                  onClick={() => setShowHistory((v) => !v)}
                  className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[11px] cursor-pointer hover:bg-white/5"
                  style={{
                    backgroundColor: showHistory ? "var(--accent-soft)" : "transparent",
                    borderColor: showHistory ? "var(--accent-border)" : "var(--border-subtle)",
                    color: showHistory ? "var(--accent-hover)" : "var(--text-secondary)",
                  }}
                  title="Toggle saved AI chat threads"
                >
                  <History className="w-3.5 h-3.5" />
                  <span className="font-mono text-[10px]">{sessions.length}</span>
                </button>

                <button
                  onClick={() => setShowPlaybooks((v) => !v)}
                  className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[11px] font-medium cursor-pointer hover:bg-white/5"
                  style={{
                    backgroundColor: showPlaybooks ? "rgba(6,182,212,0.14)" : "transparent",
                    borderColor: showPlaybooks ? "rgba(6,182,212,0.4)" : "var(--border-subtle)",
                    color: showPlaybooks ? "#22D3EE" : "var(--text-secondary)",
                  }}
                  title="Toggle 1-Click Autonomous Autopilot Playbooks"
                >
                  <Rocket className="w-3.5 h-3.5" />
                  Playbooks
                </button>

                <select
                  value={settings.ai_provider}
                  onChange={(e) => {
                    const p = e.target.value as typeof settings.ai_provider;
                    const defaults: Record<string, string> = {
                      local: "Ornith-1.5 9B",
                      gemini: "gemini-2.5-flash",
                      anthropic: "claude-sonnet-4-20250514",
                      openai: "gpt-4.1-mini",
                      openrouter: "anthropic/claude-sonnet-4",
                      deepseek: "deepseek-chat",
                      groq: "llama-3.3-70b-versatile",
                      ollama: "llama3.2",
                      custom: "gpt-4.1-mini",
                    };
                    void updateSettings({ ai_provider: p, ai_model: defaults[p] ?? settings.ai_model });
                  }}
                  className="h-7 px-2 rounded-lg border text-[11px] font-medium outline-none cursor-pointer"
                  style={{
                    backgroundColor: "var(--bg-canvas)",
                    borderColor:
                      settings.ai_provider !== "local"
                        ? "var(--accent-border)"
                        : "var(--border-subtle)",
                    color:
                      settings.ai_provider !== "local"
                        ? "var(--accent-hover)"
                        : "var(--text-primary)",
                  }}
                  title="Switch between Local GPU or Cloud Frontier APIs (Gemini, Claude, ChatGPT, OpenRouter, DeepSeek, Groq, Ollama)"
                >
                  <option value="local">
                    Local GPU ({isReady ? localLlmStatus?.active_model_name : "Standby"})
                  </option>
                  <option value="gemini">Google Gemini API</option>
                  <option value="anthropic">Anthropic Claude API</option>
                  <option value="openai">OpenAI ChatGPT API</option>
                  <option value="openrouter">OpenRouter (100+ Models)</option>
                  <option value="deepseek">DeepSeek API</option>
                  <option value="groq">Groq Cloud API</option>
                  <option value="ollama">Local Ollama</option>
                  <option value="custom">Custom OpenAI API</option>
                </select>

                {settings.ai_provider !== "local" && (
                  <button
                    type="button"
                    onClick={() => setSettingsOpen(true)}
                    className="px-2 py-1 rounded-lg border text-[10.5px] font-mono cursor-pointer hover:bg-white/10"
                    style={{
                      borderColor: settings.has_api_key
                        ? "rgba(16,185,129,0.4)"
                        : "rgba(245,158,11,0.45)",
                      color: settings.has_api_key ? "#34D399" : "#FBBF24",
                    }}
                    title="Configure API Key & Model in Settings → AI & Cloud APIs"
                  >
                    {settings.ai_model || "Model"} · {settings.has_api_key || settings.ai_provider === "ollama" ? "API Ready" : "Set Key"}
                  </button>
                )}

                <span className="hidden xl:flex items-center gap-1.5 font-medium text-[11px] opacity-80">
                  <Activity
                    className="w-3.5 h-3.5"
                    style={{
                      color:
                        settings.ai_provider !== "local" || isReady
                          ? "#10B981"
                          : "var(--text-muted)",
                    }}
                  />
                  {settings.ai_provider !== "local"
                    ? `${settings.ai_provider.toUpperCase()} Cloud · 48 CRUD + MCP`
                    : isReady
                      ? `${localLlmStatus?.active_backend?.toUpperCase()} · ngl ${localLlmStatus?.gpu_layers_used}`
                      : "No local model loaded"}
                </span>

                <button
                  onClick={async () => {
                    const txt = await api.getLiveAiContextPreview();
                    setContextPreview(txt);
                  }}
                  className="flex items-center gap-1 px-2 py-0.5 rounded-md font-mono text-[10.5px] cursor-pointer hover:brightness-110"
                  style={{ backgroundColor: "var(--accent-soft)", color: "var(--accent-hover)" }}
                  title="Inspect the live Spatial World Map, Manifesto, Action Ledger, and Semantic Memory injected into GPU KV"
                >
                  <Eye className="w-3 h-3" />
                  World Map ({openTodayCount} today · 48 CRUD)
                </button>

                <button
                  onClick={() => {
                    void api.listActionLedger(30).then(setLedgerEntries).catch(() => {});
                    setShowLedger(true);
                  }}
                  className="flex items-center gap-1 px-2 py-0.5 rounded-md font-mono text-[10.5px] border cursor-pointer hover:bg-white/10"
                  style={{ borderColor: "var(--border-subtle)", color: "#22D3EE" }}
                  title="Open Shared Overseer Action Ledger — see every live change made by Local AI & External MCP agents and jump straight to its location"
                >
                  <ClipboardList className="w-3 h-3" />
                  Ledger ({ledgerEntries.length})
                </button>

                {streamStats && streamStats.tokens > 0 && (
                  <span className="font-mono text-[10.5px] px-2 py-0.5 rounded-md bg-emerald-500/15 text-emerald-400">
                    {streamStats.tok_per_sec} tok/s · TTFT {streamStats.ttft_ms}ms
                  </span>
                )}

                {isReady && (
                  <span
                    className="font-mono text-[10.5px] px-2 py-0.5 rounded-md border"
                    style={{
                      backgroundColor: "var(--bg-canvas)",
                      borderColor: "var(--border-subtle)",
                      color:
                        streamStats?.prompt_tokens_est &&
                        streamStats?.ctx_size &&
                        streamStats.prompt_tokens_est / streamStats.ctx_size > 0.78
                          ? "#FBBF24"
                          : "var(--text-muted)",
                    }}
                    title="Active Context Budget Governor automatically compacts old tool outputs & trims history to prevent context overflow"
                  >
                    ctx{" "}
                    {streamStats?.prompt_tokens_est
                      ? `${(streamStats.prompt_tokens_est / 1000).toFixed(1)}k`
                      : "auto"}{" "}
                    / {((streamStats?.ctx_size || localLlmStatus?.ctx_size || 8192) / 1000).toFixed(1)}k
                  </span>
                )}

                {isReady && (localLlmStatus?.gpu_layers_used ?? 99) < 24 && (
                  <button
                    disabled={boostingVram}
                    onClick={async () => {
                      setBoostingVram(true);
                      try {
                        const st = await api.boostLocalLlmVram();
                        await refreshLocalLlm();
                        pushToast(
                          `VRAM reclaimed — reloaded at ngl ${st.gpu_layers_used} for peak GPU speed!`,
                          "success"
                        );
                      } catch (err) {
                        pushToast(`GPU boost failed: ${String(err)}`, "error");
                      } finally {
                        setBoostingVram(false);
                      }
                    }}
                    className="flex items-center gap-1 px-2 py-0.5 rounded-md text-[10.5px] font-semibold bg-amber-500/20 text-amber-300 border border-amber-500/40 cursor-pointer hover:brightness-110 disabled:opacity-50"
                    title="Hibernate idle social webviews, clean stale VRAM, and reload model at full GPU layers"
                  >
                    <Gauge className={`w-3 h-3 ${boostingVram ? "animate-spin" : ""}`} />
                    {boostingVram ? "Boosting..." : "Boost GPU"}
                  </button>
                )}
              </div>

              <div className="flex items-center gap-2">
                {/* Instant vs Deep Think Mode */}
                <button
                  onClick={async () => {
                    const next = !fastMode;
                    setFastMode(next);
                    await api.updateLocalLlmConfig({ fast_mode: next });
                  }}
                  className="flex items-center gap-1 px-2.5 py-1 rounded-lg border text-[11px] font-medium cursor-pointer transition-colors"
                  style={{
                    backgroundColor: fastMode ? "rgba(16,185,129,0.14)" : "rgba(168,85,247,0.16)",
                    borderColor: fastMode ? "rgba(16,185,129,0.4)" : "rgba(168,85,247,0.4)",
                    color: fastMode ? "#34D399" : "#C084FC",
                  }}
                  title="Instant Mode skips internal <think> monologue for ultra-fast answers. Switch to Deep Think for complex reasoning."
                >
                  {fastMode ? <Zap className="w-3 h-3" /> : <Brain className="w-3 h-3" />}
                  {fastMode ? "Instant Speed" : "Deep Think"}
                </button>

                <label className="flex items-center gap-1.5 text-[11px] cursor-pointer opacity-80">
                  <input
                    type="checkbox"
                    checked={enableMcp}
                    onChange={(e) => setEnableMcp(e.target.checked)}
                    className="accent-indigo-500"
                  />
                  <span>MCP ({mcpTools.length})</span>
                </label>

                {isReady ? (
                  <button
                    onClick={async () => {
                      await api.stopLocalLlmModel();
                      await refreshLocalLlm();
                      pushToast("Unloaded model — GPU VRAM freed", "info");
                    }}
                    className="flex items-center gap-1 px-2.5 py-1 rounded-lg border text-[11px] text-rose-400 cursor-pointer hover:bg-rose-500/15"
                    style={{ borderColor: "rgba(244,63,94,0.35)" }}
                  >
                    <Square className="w-3 h-3" /> Unload
                  </button>
                ) : (
                  <button
                    onClick={() => setTab("models")}
                    className="flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11px] font-semibold text-white cursor-pointer"
                    style={{ backgroundColor: "var(--accent)" }}
                  >
                    <Play className="w-3 h-3" /> Load Model
                  </button>
                )}
              </div>
            </div>

            {/* Live AI Neural Engine & PC Hardware Mini-Dashboard Cockpit */}
            <AiTelemetryCockpit
              streaming={streaming}
              livePhase={livePhase}
              onStopStream={() => void api.stopAiStream()}
              onRestartEngine={async () => {
                try {
                  const st = await api.restartLocalLlmModel();
                  await refreshLocalLlm();
                  pushToast(
                    `GPU Engine restarted (${st.active_model_name ?? "ready"} · ngl ${st.gpu_layers_used})`,
                    "success"
                  );
                } catch (e) {
                  pushToast(`Engine restart failed: ${String(e)}`, "error");
                }
              }}
              onBoostVram={async () => {
                try {
                  const st = await api.boostLocalLlmVram();
                  await refreshLocalLlm();
                  pushToast(
                    `VRAM reclaimed — reloaded at ngl ${st.gpu_layers_used}!`,
                    "success"
                  );
                } catch (e) {
                  pushToast(`VRAM boost failed: ${String(e)}`, "error");
                }
              }}
            />

            {/* 6 One-Click Autonomous Autopilot Playbooks */}
            <AnimatePresence initial={false}>
              {showPlaybooks && (
                <motion.div
                  key="playbooks-grid"
                  initial={{ opacity: 0, height: 0 }}
                  animate={{ opacity: 1, height: "auto" }}
                  exit={{ opacity: 0, height: 0 }}
                  transition={springs.layout}
                  className="overflow-hidden shrink-0"
                >
                  <div className="grid grid-cols-2 lg:grid-cols-3 gap-2">
                    {AUTOPILOT_PLAYBOOKS.map((pb) => {
                      const Icon =
                        pb.icon === "sun"
                          ? Sun
                          : pb.icon === "calendar"
                            ? Calendar
                            : pb.icon === "clapperboard"
                              ? Clapperboard
                              : pb.icon === "clipboard"
                                ? ClipboardList
                                : pb.icon === "shield"
                                  ? Shield
                                  : FilePenLine;
                      return (
                        <motion.button
                          key={pb.id}
                          whileTap={{ scale: 0.98 }}
                          disabled={streaming}
                          onClick={() => void handleSendPrompt(pb.prompt)}
                          className="rounded-xl border p-2.5 text-left surface-card cursor-pointer disabled:opacity-40 flex items-start gap-2.5"
                          style={{
                            backgroundColor: "var(--bg-surface)",
                            borderColor: "var(--border-subtle)",
                          }}
                        >
                          <span
                            className="w-7 h-7 rounded-lg flex items-center justify-center shrink-0"
                            style={{ backgroundColor: `${pb.color}20`, color: pb.color }}
                          >
                            <Icon className="w-3.5 h-3.5" />
                          </span>
                          <div className="min-w-0">
                            <div className="text-xs font-semibold truncate">{pb.title}</div>
                            <div className="text-[10.5px] truncate" style={{ color: "var(--text-muted)" }}>
                              {pb.subtitle}
                            </div>
                          </div>
                        </motion.button>
                      );
                    })}
                  </div>
                </motion.div>
              )}
            </AnimatePresence>

            {/* Chat Message Stream */}
            <div
              ref={chatScrollRef}
              className="flex-1 overflow-y-auto rounded-2xl border px-6 py-5 space-y-4"
              style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
            >
              {messages.map((m, idx) => (
                <motion.div
                  key={idx}
                  initial={{ opacity: 0, y: 6 }}
                  animate={{ opacity: 1, y: 0 }}
                  transition={springs.snappy}
                  className={`flex flex-col ${m.role === "user" ? "items-end" : "items-start"}`}
                >
                  <div
                    className="max-w-[88%] rounded-2xl px-4 py-2.5 selectable"
                    style={{
                      backgroundColor: m.role === "user" ? "var(--accent)" : "var(--bg-elevated)",
                      color: m.role === "user" ? "#FFFFFF" : "var(--text-primary)",
                      border: m.role === "user" ? "none" : "1px solid var(--border-subtle)",
                    }}
                  >
                    <MarkdownRenderer content={m.content} inverted={m.role === "user"} />
                  </div>
                  {m.tool_calls && m.tool_calls.length > 0 && (
                    <div className="mt-1.5 w-full space-y-1.5">
                      <div className="flex flex-wrap items-center gap-1.5">
                        {m.tool_calls.map((tc, i) => {
                          const jump = toolJumpTarget(tc.tool_name, tc.result);
                          return (
                            <div key={i} className="flex items-center gap-1">
                              <span
                                className="px-2 py-0.5 rounded-lg border font-mono text-[10px] flex items-center gap-1"
                                style={{
                                  backgroundColor: "var(--code-bg)",
                                  borderColor: tc.is_error
                                    ? "rgba(244,63,94,0.4)"
                                    : "var(--border-subtle)",
                                }}
                              >
                                <Wrench className="w-2.5 h-2.5 text-emerald-400" />
                                <span className="text-emerald-400">{tc.server_name}</span>
                                <span>→</span>
                                <span>{tc.tool_name}</span>
                              </span>
                              {jump && !tc.is_error && (
                                <button
                                  onClick={() =>
                                    jump.section === "month"
                                      ? openCalendarOnDate(jump.date)
                                      : setSection(jump.section)
                                  }
                                  className="flex items-center gap-1 px-2 py-0.5 rounded-lg border text-[10.5px] font-medium cursor-pointer hover:brightness-125"
                                  style={{
                                    backgroundColor: "var(--accent-soft)",
                                    borderColor: "var(--accent-border)",
                                    color: "var(--accent-hover)",
                                  }}
                                >
                                  {jump.label}
                                  <ArrowRight className="w-2.5 h-2.5" />
                                </button>
                              )}
                            </div>
                          );
                        })}
                      </div>

                      {m.tool_calls.map((tc, i) => {
                        const card = !tc.is_error ? extractActionCard(tc.result) : null;
                        const uiRes = !tc.is_error ? extractMcpUiResource(tc.result) : null;
                        const srv = uiRes
                          ? mcpServers.find((s) => s.name === tc.server_name)
                          : undefined;
                        if (!card && !uiRes) return null;
                        return (
                          <React.Fragment key={`rich-${i}`}>
                            {card && <AiActionCard card={card} />}
                            {uiRes && (
                              <div className="max-w-xl mt-2">
                                <SandboxedWidgetFrame
                                  title={uiRes.title || `${tc.server_name}: ${tc.tool_name}`}
                                  serverId={srv?.id}
                                  resourceUri={uiRes.resourceUri}
                                  badge="MCP App"
                                />
                              </div>
                            )}
                          </React.Fragment>
                        );
                      })}
                    </div>
                  )}
                </motion.div>
              ))}

              {/* Live Streaming Bubble */}
              {streaming && (
                <div className="flex flex-col items-start space-y-1.5">
                  {streamReasoning && (
                    <div
                      className="max-w-[85%] rounded-xl px-3 py-2 text-[11px] font-mono opacity-70 whitespace-pre-wrap border"
                      style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                    >
                      <div className="text-[10px] uppercase tracking-wider text-purple-400 mb-1">
                        Thinking...
                      </div>
                      {streamReasoning}
                    </div>
                  )}
                  <div
                    className="max-w-[88%] rounded-2xl px-4 py-2.5 border space-y-2"
                    style={{ backgroundColor: "var(--bg-elevated)", borderColor: "var(--accent-border)" }}
                  >
                    {streamTools.length > 0 && (
                      <div className="flex flex-wrap items-center gap-1.5">
                        {streamTools.map((tc, i) => (
                          <span
                            key={i}
                            className="px-2 py-0.5 rounded-lg border font-mono text-[10px] flex items-center gap-1"
                            style={{
                              backgroundColor: "var(--code-bg)",
                              borderColor: tc.is_error
                                ? "rgba(244,63,94,0.4)"
                                : "rgba(16,185,129,0.35)",
                            }}
                          >
                            <Wrench className="w-2.5 h-2.5 text-emerald-400" />
                            <span className="text-emerald-400">{tc.server_name}</span>
                            <span>→</span>
                            <span>{tc.tool_name}</span>
                          </span>
                        ))}
                      </div>
                    )}
                    {streamText ? (
                      <MarkdownRenderer content={streamText} />
                    ) : (
                      <span className="flex items-center gap-2 text-xs opacity-80">
                        <Sparkles className="w-3.5 h-3.5 animate-pulse" style={{ color: "var(--accent)" }} />
                        {livePhase?.detail
                          ? livePhase.detail
                          : streamTools.length > 0
                            ? `Completed ${streamTools.length} tool call(s) — generating response...`
                            : "Prefilling KV cache on GPU..."}
                      </span>
                    )}
                  </div>
                </div>
              )}
            </div>

            {/* Live @Context Pin Chips + Quick Prompts */}
            <div className="space-y-1.5 shrink-0">
              <div className="flex flex-wrap items-center gap-1.5">
                <span className="text-[10px] font-mono uppercase tracking-wider opacity-55 mr-0.5">
                  Pin Live Context:
                </span>
                {CONTEXT_PIN_CHIPS.map((chip) => {
                  const active = pinnedContextTokens.includes(chip.token);
                  return (
                    <button
                      key={chip.token}
                      type="button"
                      disabled={streaming}
                      onClick={() =>
                        setPinnedContextTokens((prev) =>
                          prev.includes(chip.token)
                            ? prev.filter((x) => x !== chip.token)
                            : [...prev, chip.token]
                        )
                      }
                      className="px-2 py-0.5 rounded-lg border font-mono text-[10.5px] cursor-pointer transition-colors disabled:opacity-40"
                      style={{
                        backgroundColor: active ? "var(--accent-soft)" : "var(--bg-surface)",
                        borderColor: active ? "var(--accent-border)" : "var(--border-subtle)",
                        color: active ? "var(--accent-hover)" : "var(--text-muted)",
                      }}
                      title={`Inject compact live ${chip.label} snapshot directly on Round 0 (zero wasted tool calls)`}
                    >
                      {active ? "✓ " : "+ "}
                      {chip.label}
                    </button>
                  );
                })}
              </div>

              <div className="flex flex-wrap gap-1.5">
                {SMART_PROMPTS.map((qp) => (
                  <button
                    key={qp}
                    disabled={streaming}
                    onClick={() => void handleSendPrompt(qp)}
                    className="px-2.5 py-1 rounded-xl border text-[11px] cursor-pointer hover:bg-white/5 transition-colors disabled:opacity-40"
                    style={{
                      backgroundColor: "var(--bg-surface)",
                      borderColor: "var(--border-subtle)",
                      color: "var(--text-secondary)",
                    }}
                  >
                    {qp}
                  </button>
                ))}
              </div>
            </div>

            {/* Prompt Composer */}
            <form
              onSubmit={(e) => {
                e.preventDefault();
                void handleSendPrompt();
              }}
              className="flex items-end gap-2 shrink-0"
            >
              <AutoGrowTextarea
                value={input}
                minRows={1}
                maxHeight={180}
                submitOnEnter
                onChange={(e) => setInput(e.target.value)}
                onEnterSubmit={() => {
                  if (!streaming && input.trim()) {
                    void handleSendPrompt();
                  }
                }}
                placeholder={
                  settings.ai_provider !== "local"
                    ? `Ask ${settings.ai_provider.toUpperCase()} (${settings.ai_model}) anything — Shift+Enter for new line...`
                    : isReady
                      ? `Ask ${localLlmStatus?.active_model_name} anything — Shift+Enter for new line...`
                      : 'Switch to a Cloud API above, or load a local GGUF model in the Models tab...'
                }
                className="flex-1 rounded-2xl border px-4 py-3 text-sm leading-relaxed outline-none focus:border-[var(--accent-border)]"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              />
              {streaming ? (
                <button
                  type="button"
                  onClick={() => void api.stopAiStream()}
                  className="flex items-center gap-1.5 px-4 py-3 rounded-2xl bg-rose-500 text-white text-xs font-semibold cursor-pointer shrink-0"
                >
                  <Square className="w-3.5 h-3.5" /> Stop
                </button>
              ) : (
                <button
                  type="submit"
                  disabled={!input.trim()}
                  className="flex items-center gap-1.5 px-5 py-3 rounded-2xl text-white text-xs font-semibold cursor-pointer disabled:opacity-40 shrink-0"
                  style={{ backgroundColor: "var(--accent)" }}
                >
                  <Send className="w-3.5 h-3.5" /> Send
                </button>
              )}
            </form>
          </div>
        </div>
      )}

      {/* TAB 2: CURATED MULTI-TIER MODELS + DOWNLOAD ANY LLM FROM HUGGINGFACE */}
      {tab === "models" && (
        <div className="flex-1 overflow-y-auto space-y-5 pr-1">
          {/* Curated Multi-Tier Models (4GB -> 24GB+ VRAM & CPU-Friendly) */}
          <section className="space-y-2.5">
            <div className="flex items-center justify-between">
              <h2 className="text-xs font-semibold uppercase tracking-wider flex items-center gap-1.5" style={{ color: "var(--text-muted)" }}>
                <Sparkles className="w-3.5 h-3.5 text-cyan-400" />
                Curated Local Models — 4B to 27B+ (Auto-Matched to Your Hardware)
              </h2>
              <button
                onClick={() => void refreshLocalLlm()}
                className="flex items-center gap-1 text-[11px] opacity-70 hover:opacity-100 cursor-pointer"
              >
                <RefreshCw className="w-3 h-3" /> Refresh
              </button>
            </div>

            <div className="grid grid-cols-1 lg:grid-cols-2 gap-3">
              {/* Native DFlash Speculative Accelerator Hero Banner (1.8x–3x Faster Lossless Generation on Consumer GPUs!) */}
              {(() => {
                const dflashEntry = localLlmModels.find((x) =>
                  x.file_name.toLowerCase().includes("dflash")
                );
                const dflashReady = Boolean(dflashEntry?.downloaded);
                const dflashDl = dflashEntry ? downloads[dflashEntry.id] : undefined;
                const bestOrnith =
                  localLlmModels.find((x) => x.id === "ornith-1.5-9b-iq4xs" && x.downloaded) ??
                  localLlmModels.find((x) => x.id === "ornith-1.5-9b-q4km" && x.downloaded);
                const dflashActive = Boolean(
                  isReady && localLlmStatus?.spec_accelerator?.toLowerCase().includes("dflash")
                );
                const vramTotalGb = (localLlmStatus?.hardware?.vram_total_mb ?? 0) / 1024;
                const vramTightForNvfp4 =
                  (localLlmStatus?.hardware?.vram_total_mb ?? 0) > 0 &&
                  (localLlmStatus?.hardware?.vram_total_mb ?? 0) < 10_000;

                return (
                  <>
                    <div
                      className="rounded-2xl border p-4 space-y-2.5 surface-card lg:col-span-2"
                      style={{
                        background:
                          "linear-gradient(135deg, rgba(6, 36, 48, 0.9), rgba(5, 22, 34, 0.94))",
                        borderColor: dflashActive
                          ? "rgba(52, 211, 153, 0.55)"
                          : "rgba(34, 211, 238, 0.42)",
                      }}
                    >
                      <div className="flex flex-wrap items-start justify-between gap-3">
                        <div className="min-w-0 flex-1 space-y-1">
                          <div className="flex flex-wrap items-center gap-1.5">
                            <span className="text-sm font-bold text-cyan-50">
                              Native DFlash Speculative Accelerator (Maximum Native Speed)
                            </span>
                            <span className="font-mono text-[10px] px-1.5 py-0.5 rounded bg-cyan-500/20 text-cyan-300 border border-cyan-400/35">
                              1.8x–3x Lossless · Native CUDA
                            </span>
                            {dflashActive ? (
                              <span className="font-mono text-[10px] px-1.5 py-0.5 rounded bg-emerald-500/20 text-emerald-300 border border-emerald-400/40">
                                LIVE · {localLlmStatus?.spec_accelerator}
                              </span>
                            ) : dflashReady ? (
                              <span className="font-mono text-[10px] px-1.5 py-0.5 rounded bg-emerald-500/15 text-emerald-300">
                                Installed · Auto-Attaches on Load
                              </span>
                            ) : null}
                          </div>
                          <p
                            className="text-[11px] leading-relaxed"
                            style={{ color: "var(--text-secondary)" }}
                          >
                            Drafts multiple tokens in parallel using Ornith-1.5&apos;s official block-diffusion head (only <strong>669 MB</strong>) while keeping <strong>100% lossless accuracy</strong>, full 58-tool DARWIN parity, and automatic on-demand Vision (so text chat never wastes VRAM on <code className="font-mono">mmproj</code>). Pair with <strong>Ornith-1.5 9B Turbo (IQ4_XS · 4.84 GB)</strong> for peak zero-spill speed!
                          </p>
                        </div>

                        <div className="flex items-center gap-2 shrink-0">
                          {dflashReady && bestOrnith ? (
                            <button
                              type="button"
                              disabled={startingModelId === bestOrnith.id}
                              onClick={() => void handleStartModel(bestOrnith)}
                              className="holo-cta px-3.5 py-1.5 rounded-xl text-xs font-bold cursor-pointer disabled:opacity-50"
                            >
                              {startingModelId === bestOrnith.id
                                ? "Launching GPU + DFlash..."
                                : dflashActive
                                  ? `Reload ${bestOrnith.name} + DFlash`
                                  : `Launch ${bestOrnith.name} + DFlash`}
                            </button>
                          ) : dflashEntry && !dflashReady && !dflashDl ? (
                            <button
                              type="button"
                              onClick={() => void handleDownloadModel(dflashEntry)}
                              className="holo-cta px-3.5 py-1.5 rounded-xl text-xs font-bold cursor-pointer"
                            >
                              Download DFlash (669 MB)
                            </button>
                          ) : null}
                        </div>
                      </div>
                    </div>

                    {/* External vLLM / TensorRT-LLM NVFP4 Bridge Card (Honestly VRAM-Gated!) */}
                    <div
                      className="rounded-2xl border p-3.5 space-y-2.5 surface-card lg:col-span-2"
                      style={{
                        background: "rgba(5, 16, 26, 0.78)",
                        borderColor: vramTightForNvfp4
                          ? "rgba(245, 158, 11, 0.34)"
                          : "rgba(34, 211, 238, 0.28)",
                      }}
                    >
                      <div className="flex flex-wrap items-start justify-between gap-3">
                        <div className="min-w-0 flex-1 space-y-1">
                          <div className="flex flex-wrap items-center gap-1.5">
                            <span className="text-xs font-semibold text-slate-100">
                              External Bridge: Ornith-1.5 9B NVFP4 (vLLM / TensorRT-LLM)
                            </span>
                            <span className="font-mono text-[10px] px-1.5 py-0.5 rounded bg-white/10 text-slate-300">
                              8.21 GiB Safetensors
                            </span>
                            {vramTightForNvfp4 ? (
                              <span className="font-mono text-[10px] px-1.5 py-0.5 rounded bg-amber-500/15 text-amber-300 border border-amber-400/30">
                                Needs ≥12 GB VRAM · Detected {vramTotalGb.toFixed(1)} GB
                              </span>
                            ) : (
                              <span className="font-mono text-[10px] px-1.5 py-0.5 rounded bg-emerald-500/15 text-emerald-300">
                                Compatible with 12GB+ GPUs
                              </span>
                            )}
                          </div>
                          <p
                            className="text-[10.5px] leading-relaxed"
                            style={{ color: "var(--text-muted)" }}
                          >
                            {vramTightForNvfp4 ? (
                              <>
                                <strong className="text-amber-300">Not recommended for your current GPU VRAM:</strong>{" "}
                                <code className="font-mono">ornith-ai/Ornith-1.5-9B-NVFP4</code> weighs{" "}
                                <strong>8.21 GiB</strong> (BF16 embeddings/vision + FP8 linear attention) and requires an external Linux/WSL2{" "}
                                <code className="font-mono">vllm serve</code> server running on port 8000. Use{" "}
                                <strong className="text-cyan-300">Ornith-1.5 GGUF + Native DFlash</strong> above for maximum native speed!
                              </>
                            ) : (
                              <>
                                Run <code className="font-mono text-cyan-300">vllm serve ornith-ai/Ornith-1.5-9B-NVFP4 --max-model-len 16384 --port 8000</code> first in a terminal (requires vLLM ≥ 0.19.1), then click Connect below.
                              </>
                            )}
                          </p>
                        </div>
                        <div className="flex items-center gap-2 shrink-0">
                          <button
                            type="button"
                            onClick={() => {
                              void api.copyTextToClipboard(
                                "vllm serve ornith-ai/Ornith-1.5-9B-NVFP4 --max-model-len 16384 --port 8000"
                              );
                              pushToast("Copied vLLM NVFP4 launch command!", "success");
                            }}
                            className="px-2.5 py-1.5 rounded-xl border text-[11px] font-medium cursor-pointer hover:bg-white/10"
                            style={{ borderColor: "rgba(148,163,184,0.28)", color: "#CBD5E1" }}
                          >
                            Copy vLLM Cmd
                          </button>
                          <button
                            type="button"
                            onClick={async () => {
                              try {
                                const probe = await fetch("http://127.0.0.1:8000/v1/models", {
                                  signal: AbortSignal.timeout(1500),
                                });
                                if (!probe.ok) {
                                  throw new Error(`HTTP ${probe.status}`);
                                }
                              } catch {
                                pushToast(
                                  "No vLLM server detected on 127.0.0.1:8000 — start `vllm serve` first, or use Native DFlash above!",
                                  "warning"
                                );
                                return;
                              }
                              await updateSettings({
                                ai_provider: "custom",
                                ai_model: "ornith-ai/Ornith-1.5-9B-NVFP4",
                                ai_endpoint: "http://127.0.0.1:8000/v1/chat/completions",
                              });
                              pushToast(
                                "Connected DARWIN to live vLLM NVFP4 server on 127.0.0.1:8000!",
                                "success"
                              );
                              onModelLoaded?.();
                            }}
                            className="px-2.5 py-1.5 rounded-xl border text-[11px] font-semibold cursor-pointer hover:bg-white/10"
                            style={{ borderColor: "rgba(34,211,238,0.32)", color: "#67E8F9" }}
                            title="Requires an active vLLM server listening on http://127.0.0.1:8000"
                          >
                            Connect :8000
                          </button>
                        </div>
                      </div>
                    </div>
                  </>
                );
              })()}

              {defaultModels.map((m) => {
                const dl = downloads[m.id];
                const isCompanion =
                  m.file_name.toLowerCase().includes("dflash") ||
                  m.file_name.toLowerCase().includes("mmproj");
                const isActive = localLlmStatus?.active_model_id === m.id && isReady;
                const isStarting = startingModelId === m.id;
                const hasPartial = !m.downloaded && m.partial_bytes > 0;
                const fitBadge = getModelFitBadge(m.vram_est_gb);

                return (
                  <div
                    key={m.id}
                    className={`rounded-2xl border p-4 space-y-3 surface-card ${isActive ? "aurora-rim" : ""}`}
                    style={{
                      backgroundColor: "var(--bg-surface)",
                      borderColor: isActive ? "var(--accent-border)" : "var(--border-subtle)",
                    }}
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className="text-sm font-semibold">{m.name}</span>
                          <span className="font-mono text-[10px] px-1.5 py-0.5 rounded bg-indigo-500/20 text-indigo-300">
                            {m.quant}
                          </span>
                          <span
                            className="font-mono text-[10px] px-1.5 py-0.5 rounded"
                            style={{ backgroundColor: fitBadge.bg, color: fitBadge.color }}
                          >
                            {fitBadge.label}
                          </span>
                        </div>
                        <p className="text-[11px] mt-1 leading-relaxed" style={{ color: "var(--text-muted)" }}>
                          {m.description}
                        </p>
                        <div className="font-mono text-[10px] mt-1 opacity-60 truncate">
                          {m.repo_id} · {fmtBytes(m.size_bytes)}
                        </div>
                      </div>
                    </div>

                    {dl && (
                      <div className="space-y-1">
                        <div className="flex items-center justify-between font-mono text-[10.5px]">
                          <span className="text-cyan-400">
                            {dl.percent.toFixed(1)}% · {fmtBytes(dl.downloaded_bytes)} / {fmtBytes(dl.total_bytes)}
                          </span>
                          <span className="opacity-75">
                            {dl.speed_mbps} MB/s {fmtEta(dl.eta_secs)}
                          </span>
                        </div>
                        <div className="h-2 rounded-full overflow-hidden" style={{ backgroundColor: "var(--bg-hover)" }}>
                          <div
                            className="h-full rounded-full transition-all"
                            style={{ width: `${dl.percent}%`, backgroundColor: "var(--accent)" }}
                          />
                        </div>
                      </div>
                    )}

                    <div className="flex items-center justify-between gap-2 pt-1">
                      <div className="flex items-center gap-1.5">
                        {dl ? (
                          <button
                            onClick={() => void api.cancelLocalLlmDownload(m.id)}
                            className="flex items-center gap-1 px-3 py-1.5 rounded-xl border text-xs text-rose-400 cursor-pointer hover:bg-rose-500/15"
                            style={{ borderColor: "rgba(244,63,94,0.35)" }}
                          >
                            <X className="w-3.5 h-3.5" /> Pause / Cancel
                          </button>
                        ) : m.downloaded ? (
                          isCompanion ? (
                            <span className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl border text-[11px] font-mono text-cyan-300 bg-cyan-500/10 border-cyan-400/30">
                              <Check className="w-3 h-3" />
                              Auto-Attached on Load
                            </span>
                          ) : isActive ? (
                            <button
                              onClick={async () => {
                                await api.stopLocalLlmModel();
                                await refreshLocalLlm();
                              }}
                              className="flex items-center gap-1.5 px-3.5 py-1.5 rounded-xl border text-xs font-medium text-rose-400 cursor-pointer hover:bg-rose-500/15"
                              style={{ borderColor: "rgba(244,63,94,0.35)" }}
                            >
                              <Square className="w-3 h-3" /> Stop Model
                            </button>
                          ) : (
                            <button
                              disabled={isStarting}
                              onClick={() => void handleStartModel(m)}
                              className="flex items-center gap-1.5 px-3.5 py-1.5 rounded-xl text-xs font-semibold text-white cursor-pointer disabled:opacity-50"
                              style={{ backgroundColor: "var(--accent)" }}
                            >
                              <Play className="w-3 h-3" />
                              {isStarting ? "Loading VRAM..." : "Load on GPU"}
                            </button>
                          )
                        ) : (
                          <button
                            onClick={() => void handleDownloadModel(m)}
                            className="flex items-center gap-1.5 px-3.5 py-1.5 rounded-xl text-xs font-semibold text-white cursor-pointer"
                            style={{ backgroundColor: "var(--accent)" }}
                          >
                            <Download className="w-3.5 h-3.5" />
                            {hasPartial
                              ? `Resume (${fmtBytes(m.partial_bytes)} saved)`
                              : `Download (${fmtBytes(m.size_bytes)})`}
                          </button>
                        )}
                      </div>

                      {m.downloaded && (
                        <div className="flex items-center gap-2">
                          <span className="text-[10.5px] font-mono text-emerald-400 flex items-center gap-1">
                            <Check className="w-3 h-3" /> Downloaded
                          </span>
                          <button
                            onClick={async () => {
                              await api.deleteLocalLlmModel(m.id);
                              await refreshLocalLlm();
                              pushToast(`Deleted ${m.name} from disk`, "info");
                            }}
                            className="p-1.5 rounded-lg hover:bg-rose-500/15 hover:text-rose-400 cursor-pointer"
                            style={{ color: "var(--text-muted)" }}
                            title="Delete GGUF file"
                          >
                            <Trash2 className="w-3.5 h-3.5" />
                          </button>
                        </div>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          </section>

          {/* Custom / User-Downloaded Models */}
          {customModels.length > 0 && (
            <section className="space-y-2.5">
              <h2 className="text-xs font-semibold uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
                Your Custom &amp; Imported GGUF Models ({customModels.length})
              </h2>
              <div className="grid grid-cols-1 lg:grid-cols-2 gap-3">
                {customModels.map((m) => {
                  const dl = downloads[m.id];
                  const isCompanion =
                    m.file_name.toLowerCase().includes("dflash") ||
                    m.file_name.toLowerCase().includes("mmproj");
                  const isActive = localLlmStatus?.active_model_id === m.id && isReady;
                  return (
                    <div
                      key={m.id}
                      className="rounded-2xl border p-3.5 flex items-center justify-between gap-3 surface-card"
                      style={{
                        backgroundColor: "var(--bg-surface)",
                        borderColor: isActive ? "var(--accent-border)" : "var(--border-subtle)",
                      }}
                    >
                      <div className="min-w-0">
                        <div className="flex items-center gap-1.5">
                          <span className="text-xs font-semibold truncate">{m.name}</span>
                          <span className="font-mono text-[10px] px-1.5 py-0.5 rounded bg-white/10">
                            {m.quant}
                          </span>
                        </div>
                        <div className="text-[10.5px] font-mono opacity-60 truncate">
                          {m.repo_id} · {fmtBytes(m.size_bytes)}
                        </div>
                        {dl && (
                          <div className="text-[10.5px] font-mono text-cyan-400 mt-1">
                            {dl.percent.toFixed(1)}% · {dl.speed_mbps} MB/s
                          </div>
                        )}
                      </div>
                      <div className="flex items-center gap-1.5 shrink-0">
                        {m.downloaded ? (
                          isCompanion ? (
                            <span className="px-2.5 py-1 rounded-xl border text-[10.5px] font-mono text-cyan-300 bg-cyan-500/10 border-cyan-400/25">
                              {m.file_name.toLowerCase().includes("mmproj") ? "Auto Vision" : "Auto Draft"}
                            </span>
                          ) : (
                            <button
                              disabled={startingModelId === m.id}
                              onClick={() => void handleStartModel(m)}
                              className="px-3 py-1.5 rounded-xl text-xs font-semibold text-white cursor-pointer"
                              style={{ backgroundColor: isActive ? "#10B981" : "var(--accent)" }}
                            >
                              {isActive ? "Active" : startingModelId === m.id ? "Loading..." : "Load"}
                            </button>
                          )
                        ) : (
                          <button
                            onClick={() => void handleDownloadModel(m)}
                            className="px-3 py-1.5 rounded-xl border text-xs cursor-pointer"
                            style={{ borderColor: "var(--border-subtle)" }}
                          >
                            Download
                          </button>
                        )}
                        <button
                          onClick={async () => {
                            await api.deleteLocalLlmModel(m.id);
                            await refreshLocalLlm();
                          }}
                          className="p-1.5 rounded-lg hover:bg-rose-500/15 hover:text-rose-400 cursor-pointer"
                          style={{ color: "var(--text-muted)" }}
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            </section>
          )}

          {/* Live HuggingFace GGUF Downloader (Download ANY LLM!) */}
          <section
            className="rounded-2xl border p-4 space-y-3"
            style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
          >
            <div>
              <h2 className="text-sm font-semibold flex items-center gap-2">
                <Search className="w-4 h-4 text-cyan-400" />
                Download Any LLM from HuggingFace Hub (GGUF)
              </h2>
              <p className="text-[11px] mt-0.5" style={{ color: "var(--text-muted)" }}>
                Search any GGUF model on HuggingFace (4B to 70B+ — e.g., `gemma 3`, `llama 3.3`, `deepseek r1`, `qwen 3.5`, `mistral`, `ternary bonsai`) or paste a `user/repo-GGUF` directly. Every file is automatically checked against your detected hardware.
              </p>
            </div>

            <form onSubmit={handleSearchHf} className="flex items-center gap-2">
              <input
                value={hfQuery}
                onChange={(e) => setHfQuery(e.target.value)}
                placeholder="Search HuggingFace GGUF models (e.g., gemma-3, llama-3.1-8b, deepseek-r1, mistral, ornith)..."
                className="flex-1 rounded-xl border px-3 py-2 text-xs outline-none"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
              />
              <button
                type="submit"
                disabled={hfSearching}
                className="px-4 py-2 rounded-xl text-xs font-semibold text-white cursor-pointer"
                style={{ backgroundColor: "var(--accent)" }}
              >
                {hfSearching ? "Searching..." : "Search Hub"}
              </button>
              {hfQuery.includes("/") && (
                <button
                  type="button"
                  onClick={() => void handleInspectRepo(hfQuery.trim())}
                  className="px-3 py-2 rounded-xl border text-xs font-medium cursor-pointer hover:bg-white/10"
                  style={{ borderColor: "var(--border-strong)" }}
                >
                  Open Repo
                </button>
              )}
            </form>

            {hfHits.length > 0 && (
              <div className="grid grid-cols-1 md:grid-cols-2 gap-2 max-h-56 overflow-y-auto pr-1">
                {hfHits.map((hit) => (
                  <button
                    key={hit.repo_id}
                    onClick={() => void handleInspectRepo(hit.repo_id)}
                    className="p-2.5 rounded-xl border text-left cursor-pointer hover:bg-white/5 transition-colors flex items-center justify-between gap-2"
                    style={{
                      backgroundColor:
                        selectedRepo === hit.repo_id ? "var(--accent-soft)" : "var(--bg-canvas)",
                      borderColor:
                        selectedRepo === hit.repo_id ? "var(--accent-border)" : "var(--border-subtle)",
                    }}
                  >
                    <span className="font-mono text-[11px] font-medium truncate">{hit.repo_id}</span>
                    <span className="font-mono text-[10px] opacity-60 shrink-0">
                      {(hit.downloads / 1000).toFixed(0)}k dl
                    </span>
                  </button>
                ))}
              </div>
            )}

            <AnimatePresence>
              {selectedRepo && (
                <motion.div
                  initial={{ opacity: 0, y: 6 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0, y: 6 }}
                  transition={springs.layout}
                  className="rounded-xl border p-3 space-y-2"
                  style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--accent-border)" }}
                >
                  <div className="flex items-center justify-between text-xs">
                    <span className="font-mono font-semibold text-cyan-400">{selectedRepo}</span>
                    <button onClick={() => setSelectedRepo(null)} className="opacity-60 hover:opacity-100 cursor-pointer">
                      <X className="w-3.5 h-3.5" />
                    </button>
                  </div>
                  {loadingRepoFiles ? (
                    <div className="text-xs opacity-60 py-2">Loading GGUF quantizations...</div>
                  ) : repoFiles.length === 0 ? (
                    <div className="text-xs opacity-60 py-2">No .gguf files found in this repo.</div>
                  ) : (
                    <div className="space-y-1.5 max-h-56 overflow-y-auto pr-1">
                      {repoFiles.map((f) => (
                        <div
                          key={f.file_name}
                          className="flex items-center justify-between gap-2 px-2.5 py-2 rounded-lg border text-xs"
                          style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                        >
                          <div className="min-w-0 flex items-center gap-2">
                            <span className="font-mono text-[10.5px] px-1.5 py-0.5 rounded bg-white/10 shrink-0">
                              {f.quant}
                            </span>
                            <span className="font-mono text-[11px] truncate">{f.file_name}</span>
                          </div>
                          <div className="flex items-center gap-2 shrink-0">
                            <span className="font-mono text-[10.5px] opacity-75">
                              {fmtBytes(f.size_bytes)}
                            </span>
                            <span
                              className="text-[10px] font-mono px-1.5 py-0.5 rounded"
                              style={{
                                backgroundColor:
                                  f.vram_fit === "fits_gpu" || f.vram_fit === "ideal_8gb" || f.vram_fit === "cpu_friendly"
                                    ? "rgba(16,185,129,0.16)"
                                    : f.vram_fit === "tight_gpu" || f.vram_fit === "tight_8gb"
                                      ? "rgba(245,158,11,0.16)"
                                      : "rgba(139,92,246,0.16)",
                                color:
                                  f.vram_fit === "fits_gpu" || f.vram_fit === "ideal_8gb" || f.vram_fit === "cpu_friendly"
                                    ? "#34D399"
                                    : f.vram_fit === "tight_gpu" || f.vram_fit === "tight_8gb"
                                      ? "#FBBF24"
                                      : "#C4B5FD",
                              }}
                            >
                              {f.vram_fit === "fits_gpu" || f.vram_fit === "ideal_8gb"
                                ? userVramGb > 0
                                  ? `Fits ${Math.round(userVramGb)}GB GPU`
                                  : "Fits GPU"
                                : f.vram_fit === "tight_gpu" || f.vram_fit === "tight_8gb"
                                  ? "Tight GPU Fit"
                                  : f.vram_fit === "cpu_friendly"
                                    ? "CPU Ready"
                                    : f.vram_fit === "cpu_heavy"
                                      ? "High RAM"
                                      : "Hybrid GPU+RAM"}
                            </span>
                            <button
                              onClick={async () => {
                                pushToast(`Downloading ${f.file_name}...`, "info");
                                try {
                                  await api.downloadHfGguf(
                                    f.repo_id,
                                    f.file_name,
                                    f.download_url,
                                    f.size_bytes
                                  );
                                  await refreshLocalLlm();
                                  pushToast(`Downloaded ${f.file_name}!`, "success");
                                } catch (e) {
                                  if (!String(e).includes("cancelled")) {
                                    pushToast(String(e), "error");
                                  }
                                }
                              }}
                              className="px-2.5 py-1 rounded-lg text-[11px] font-semibold text-white cursor-pointer"
                              style={{ backgroundColor: "var(--accent)" }}
                            >
                              Download
                            </button>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </motion.div>
              )}
            </AnimatePresence>

            {/* Import Existing Local .gguf File */}
            <div className="pt-2 border-t flex items-center gap-2" style={{ borderColor: "var(--border-subtle)" }}>
              <FolderPlus className="w-4 h-4 opacity-60 shrink-0" />
              <input
                value={importPath}
                onChange={(e) => setImportPath(e.target.value)}
                placeholder="Or register an existing local .gguf path (e.g., C:\Models\my-model.gguf)"
                className="flex-1 rounded-xl border px-3 py-1.5 font-mono text-xs outline-none"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
              />
              <button
                onClick={async () => {
                  if (!importPath.trim()) return;
                  try {
                    const rec = await api.importLocalGgufFile(importPath.trim());
                    setImportPath("");
                    await refreshLocalLlm();
                    pushToast(`Imported ${rec.name}`, "success");
                  } catch (e) {
                    pushToast(String(e), "error");
                  }
                }}
                className="px-3 py-1.5 rounded-xl border text-xs font-medium cursor-pointer hover:bg-white/10"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                Import .gguf
              </button>
            </div>
          </section>
        </div>
      )}

      {/* Shared Overseer Action Ledger Modal (Local AI + External MCP Activity Trail) */}
      <AnimatePresence>
        {showLedger && (
          <motion.div
            key="ledger-backdrop"
            variants={backdropVariants}
            initial="initial"
            animate="animate"
            exit="exit"
            className="fixed inset-0 z-50 flex items-center justify-center p-4"
            style={{ backgroundColor: "rgba(0,0,0,0.62)", backdropFilter: "blur(8px)" }}
            onClick={() => setShowLedger(false)}
          >
            <motion.div
              key="ledger-dialog"
              variants={modalVariants}
              initial="initial"
              animate="animate"
              exit="exit"
              onClick={(e) => e.stopPropagation()}
              className="w-full max-w-2xl max-h-[80vh] rounded-2xl border flex flex-col overflow-hidden"
              style={{
                backgroundColor: "var(--bg-elevated)",
                borderColor: "var(--border-strong)",
                boxShadow: "var(--shadow-elevated)",
              }}
            >
              <div
                className="px-4 py-3 border-b flex items-center justify-between"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                <div>
                  <div className="text-xs font-semibold flex items-center gap-2">
                    <ClipboardList className="w-4 h-4 text-cyan-400" />
                    Shared Overseer Action Ledger (Local AI + MCP)
                  </div>
                  <div className="text-[10.5px] opacity-60 mt-0.5">
                    Every workflow mutation recorded with exact ID &amp; location — shared live across Local GPU AI and external MCP hosts.
                  </div>
                </div>
                <div className="flex items-center gap-1.5">
                  {ledgerEntries.length > 0 && (
                    <button
                      onClick={async () => {
                        await api.clearActionLedger();
                        setLedgerEntries([]);
                        pushToast("Cleared action ledger", "info");
                      }}
                      className="px-2 py-1 rounded-lg border text-[10.5px] opacity-70 hover:opacity-100 cursor-pointer"
                      style={{ borderColor: "var(--border-subtle)" }}
                    >
                      Clear
                    </button>
                  )}
                  <button
                    onClick={() => setShowLedger(false)}
                    className="p-1 rounded-lg opacity-60 hover:opacity-100 cursor-pointer"
                  >
                    <X className="w-4 h-4" />
                  </button>
                </div>
              </div>
              <div className="flex-1 overflow-y-auto p-4 space-y-2">
                {ledgerEntries.length === 0 ? (
                  <div className="text-center py-10 text-xs opacity-60">
                    No AI or MCP workflow mutations recorded yet. Ask Local AI or an external MCP agent to create/edit tasks, storyboards, drafts, notes, or automations.
                  </div>
                ) : (
                  ledgerEntries.map((entry) => {
                    const targetSection: AppSection =
                      entry.module === "storyboard"
                        ? "storyboard"
                        : entry.module === "drafts"
                          ? "drafts"
                          : entry.module === "notes"
                            ? "notes"
                            : entry.module === "goals"
                              ? "goals"
                              : entry.module === "automations"
                                ? "automations"
                                : entry.module === "clipboard"
                                  ? "clipboard"
                                  : "today";
                    const actorColor =
                      entry.actor === "mcp_server"
                        ? "#22D3EE"
                        : entry.actor === "automation"
                          ? "#34D399"
                          : "#A78BFA";
                    return (
                      <div
                        key={entry.id}
                        className="rounded-xl border p-2.5 flex items-center justify-between gap-3 text-xs"
                        style={{
                          backgroundColor: "var(--bg-surface)",
                          borderColor: "var(--border-subtle)",
                        }}
                      >
                        <div className="min-w-0 space-y-0.5">
                          <div className="flex items-center gap-1.5 flex-wrap">
                            <span
                              className="text-[9.5px] font-mono uppercase px-1.5 py-0.5 rounded font-semibold"
                              style={{ backgroundColor: `${actorColor}22`, color: actorColor }}
                            >
                              {entry.actor === "mcp_server"
                                ? "MCP"
                                : entry.actor === "automation"
                                  ? "AUTO"
                                  : "GPU AI"}
                            </span>
                            <span className="font-mono text-[10px] opacity-65 uppercase">
                              {entry.action}
                            </span>
                            <span className="font-semibold truncate">{entry.summary}</span>
                          </div>
                          <div className="text-[10.5px] font-mono opacity-60 flex items-center gap-2 flex-wrap">
                            <span>{entry.location_hint}</span>
                            {entry.entity_id && <span>· id: {entry.entity_id}</span>}
                            <span>· {entry.created_at.slice(11, 19)} UTC</span>
                          </div>
                        </div>
                        <button
                          onClick={() => {
                            setShowLedger(false);
                            setSection(targetSection);
                          }}
                          className="flex items-center gap-1 px-2.5 py-1 rounded-lg border text-[10.5px] font-medium cursor-pointer hover:bg-white/10 shrink-0"
                          style={{
                            borderColor: "var(--border-subtle)",
                            color: "var(--accent-hover)",
                          }}
                        >
                          Jump <ArrowRight className="w-3 h-3" />
                        </button>
                      </div>
                    );
                  })
                )}
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Live Context Inspector Modal */}
      <AnimatePresence>
        {contextPreview !== null && (
          <motion.div
            key="ctx-backdrop"
            variants={backdropVariants}
            initial="initial"
            animate="animate"
            exit="exit"
            className="fixed inset-0 z-50 flex items-center justify-center p-4"
            style={{ backgroundColor: "rgba(0,0,0,0.62)", backdropFilter: "blur(8px)" }}
            onClick={() => setContextPreview(null)}
          >
            <motion.div
              key="ctx-dialog"
              variants={modalVariants}
              initial="initial"
              animate="animate"
              exit="exit"
              onClick={(e) => e.stopPropagation()}
              className="w-full max-w-2xl max-h-[80vh] rounded-2xl border flex flex-col overflow-hidden"
              style={{
                backgroundColor: "var(--bg-elevated)",
                borderColor: "var(--border-strong)",
                boxShadow: "var(--shadow-elevated)",
              }}
            >
              <div
                className="px-4 py-3 border-b flex items-center justify-between"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                <span className="text-xs font-semibold flex items-center gap-2">
                  <Eye className="w-4 h-4 text-cyan-400" />
                  Live Workspace Context Injected Into GPU KV Cache
                </span>
                <button
                  onClick={() => setContextPreview(null)}
                  className="p-1 rounded-lg opacity-60 hover:opacity-100 cursor-pointer"
                >
                  <X className="w-4 h-4" />
                </button>
              </div>
              <pre
                className="flex-1 overflow-auto p-4 font-mono text-[11px] leading-relaxed selectable whitespace-pre-wrap"
                style={{ backgroundColor: "var(--code-bg)", color: "var(--text-secondary)" }}
              >
                {contextPreview}
              </pre>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
};
