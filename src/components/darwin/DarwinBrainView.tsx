import React, { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  ArrowRight,
  AtSign,
  Brain,
  Check,
  Clapperboard,
  Cpu,
  Dna,
  Download,
  FileText,
  History,
  Link2,
  ListTodo,
  Mic,
  MicOff,
  Pin,
  Plus,
  Radio,
  RefreshCw,
  Search,
  Send,
  Settings,
  Sparkles,
  Square,
  Sun,
  Trash2,
  Unlink,
  Volume2,
  VolumeX,
  Wrench,
  X,
  Zap,
} from "lucide-react";
import { backdropVariants, modalVariants, springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type {
  AiChatMessage,
  AiChatSession,
  AiToolCallTrace,
  AppSection,
  DarwinEdge,
  DarwinNode,
  LlmEnginePhaseEvent,
  LlmStreamChunkEvent,
  LlmStreamDoneEvent,
  VoiceAmplitudeEvent,
  VoiceStatus,
  VoiceTranscriptEvent,
} from "../../types";
import {
  AiActionCard,
  extractActionCard,
  extractMcpUiResource,
} from "../common/AiActionCard";
import { AutoGrowTextarea } from "../common/AutoGrowTextarea";
import { HoloSelect, type HoloSelectOption } from "../common/HoloSelect";
import { MarkdownRenderer } from "../common/MarkdownRenderer";
import { SandboxedWidgetFrame } from "../common/SandboxedWidgetFrame";
import { AiTelemetryCockpit } from "../llm/AiTelemetryCockpit";
import { ConstellationCanvas, DARWIN_KIND_COLORS } from "./ConstellationCanvas";

const LocalLlmView = lazy(() =>
  import("../llm/LocalLlmView").then((m) => ({ default: m.LocalLlmView }))
);

const CONTEXT_PIN_CHIPS = [
  { token: "@Today", label: "Today" },
  { token: "@Storyboard", label: "Storyboard" },
  { token: "@Captions", label: "Captions" },
  { token: "@Clipboard", label: "Clipboard" },
  { token: "@Automations", label: "Flows" },
  { token: "@Goals", label: "Goals" },
  { token: "@Notes", label: "Notes" },
] as const;

const QUICK_STARTERS = [
  {
    id: "brief",
    title: "Daily Brief",
    subtitle: "Priorities + memory recall",
    accent: "#10B981",
    icon: "sun",
    prompt:
      "Give me a crisp Daily Brief combining my @Today tasks, @Goals, and the most relevant stars from DARWIN (call pulse_darwin_query if helpful). Highlight my #1 focus right now.",
  },
  {
    id: "links",
    title: "Hidden Links",
    subtitle: "Synthesize 3D constellations",
    accent: "#22D3EE",
    icon: "link",
    prompt:
      "Use pulse_darwin_query to uncover non-obvious hidden connections, overlapping patterns, or blindspots across my absorbed DARWIN constellations and recommend 3 high-leverage moves.",
  },
  {
    id: "schedule",
    title: "Plan My Day",
    subtitle: "Auto time-block today",
    accent: "#818CF8",
    icon: "zap",
    prompt:
      "Review my @Today tasks and @Goals, then call pulse_create_schedule to build a realistic time-blocked schedule for today around my highest priorities.",
  },
  {
    id: "storyboard",
    title: "Build Storyboard",
    subtitle: "5 scenes + flow arrows",
    accent: "#F59E0B",
    icon: "board",
    prompt:
      "Generate a punchy 5-scene 9:16 storyboard for my top current project using pulse_generate_storyboard (with creative flow connectors) and save a matching caption draft via pulse_create_content_draft.",
  },
] as const;

const PROVIDER_DEFAULTS: Record<string, string> = {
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

function extractResultDate(result: unknown): string | null {
  if (!result || typeof result !== "object") return null;
  const r = result as Record<string, unknown>;
  const direct = r.date ?? r.scheduled_date ?? r.due_date;
  if (typeof direct === "string" && /^\d{4}-\d{2}-\d{2}/.test(direct)) return direct.slice(0, 10);
  const taskObj = r.task as Record<string, unknown> | undefined;
  const taskDate = taskObj?.scheduled_date ?? taskObj?.due_date;
  if (typeof taskDate === "string" && /^\d{4}-\d{2}-\d{2}/.test(taskDate)) return taskDate.slice(0, 10);
  const arr = r.tasks;
  if (Array.isArray(arr) && arr.length > 0 && arr[0] && typeof arr[0] === "object") {
    const first = arr[0] as Record<string, unknown>;
    const firstDate = first.scheduled_date ?? first.due_date;
    if (typeof firstDate === "string" && /^\d{4}-\d{2}-\d{2}/.test(firstDate)) return firstDate.slice(0, 10);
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
      return { label: "Storyboard", section: "storyboard" };
    case "pulse_create_schedule":
    case "pulse_reschedule_overdue":
      return { label: "Calendar", section: "month", date: resDate };
    case "pulse_create_content_draft":
      return { label: "Caption Vault", section: "drafts" };
    case "pulse_create_task":
    case "pulse_update_task":
      return resDate
        ? { label: "Calendar", section: "month", date: resDate }
        : { label: "Today", section: "today" };
    case "pulse_complete_task":
    case "pulse_control_focus":
    case "pulse_sync_storyboard_tasks":
      return { label: "Today", section: "today" };
    case "pulse_create_goal":
      return { label: "Goals", section: "goals" };
    case "pulse_create_note":
      return { label: "Scratchpad", section: "notes" };
    case "build_or_edit_automation":
    case "test_and_control_automation":
    case "pulse_run_automation":
      return { label: "Automations", section: "automations" };
    default:
      return null;
  }
}

/**
 * Instant client-side 3D constellation resonance matcher:
 * lights up matching stars & 1-hop synapses in real time as you chat with DARWIN!
 */
function resonateConstellationForText(
  text: string,
  nodes: DarwinNode[],
  edges: DarwinEdge[]
): { nodeIds: string[]; edgeIds: string[]; topNodeId: string | null } {
  const tokens = text
    .toLowerCase()
    .replace(/[^a-z0-9\s-]/g, " ")
    .split(/\s+/)
    .filter((w) => w.length >= 3);
  if (tokens.length === 0 || nodes.length === 0) {
    return { nodeIds: [], edgeIds: [], topNodeId: null };
  }

  const scored = nodes
    .map((n) => {
      const titleL = n.title.toLowerCase();
      const contentL = n.content.toLowerCase();
      const constL = n.constellation_name.toLowerCase();
      const conceptsL = n.concepts.map((c) => c.toLowerCase());
      let score = 0;
      for (const tok of tokens) {
        if (titleL.includes(tok)) score += 4;
        if (conceptsL.some((c) => c.includes(tok))) score += 3;
        if (constL.includes(tok)) score += 2.5;
        if (contentL.includes(tok)) score += 1;
      }
      if (score > 0) score += n.luminosity * 0.8;
      return { id: n.id, score };
    })
    .filter((s) => s.score > 0)
    .sort((a, b) => b.score - a.score)
    .slice(0, 6);

  if (scored.length === 0) {
    return { nodeIds: [], edgeIds: [], topNodeId: null };
  }

  const nodeSet = new Set(scored.map((s) => s.id));
  const edgeIds: string[] = [];
  for (const e of edges) {
    if (nodeSet.has(e.source_id) || nodeSet.has(e.target_id)) {
      edgeIds.push(e.id);
      if (nodeSet.size < 12) {
        nodeSet.add(e.source_id);
        nodeSet.add(e.target_id);
      }
    }
  }
  return {
    nodeIds: Array.from(nodeSet),
    edgeIds,
    topNodeId: scored[0]?.id ?? null,
  };
}

export const DarwinBrainView: React.FC = () => {
  const {
    darwinGraph,
    refreshDarwin,
    setSection,
    openCalendarOnDate,
    handoffToTask,
    publishFlowThread,
    pushToast,
    localLlmStatus,
    localLlmModels,
    refreshLocalLlm,
    refreshProductivity,
    refreshStudio,
    pendingAiPrompt,
    clearPendingAiPrompt,
    mcpServers,
    mcpTools,
    settings,
    updateSettings,
    setSettingsOpen,
  } = usePulse();

  // 3D Constellation State
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);
  const [flyToNodeId, setFlyToNodeId] = useState<string | null>(null);
  const [constellationFilter, setConstellationFilter] = useState<string>("all");
  const [searchTerm, setSearchTerm] = useState("");
  const [activatedNodeIds, setActivatedNodeIds] = useState<string[]>([]);
  const [activatedEdgeIds, setActivatedEdgeIds] = useState<string[]>([]);
  const [showAbsorbBar, setShowAbsorbBar] = useState(false);

  // Instant Cosmic Absorb form
  const [absTitle, setAbsTitle] = useState("");
  const [absContent, setAbsContent] = useState("");
  const [absKind, setAbsKind] = useState("thought");
  const [absAiEnrich, setAbsAiEnrich] = useState(false);
  const [absorbing, setAbsorbing] = useState(false);
  const [evolving, setEvolving] = useState(false);
  const [syncingEco, setSyncingEco] = useState(false);

  // Star Inspector Editor state
  const [editTitle, setEditTitle] = useState("");
  const [editContent, setEditContent] = useState("");
  const [editConcepts, setEditConcepts] = useState("");
  const [savingStar, setSavingStar] = useState(false);
  const [linkTargetId, setLinkTargetId] = useState("");
  const [linkRel, setLinkRel] = useState("amplifies");

  // Unified Chat State (Full Streaming Local GPU + Cloud API + 58 Tools + MCP)
  const [sessions, setSessions] = useState<AiChatSession[]>([]);
  const [activeSessionId, setActiveSessionId] = useState<string | null>(null);
  const [messages, setMessages] = useState<AiChatMessage[]>([]);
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
  const [pinnedContextTokens, setPinnedContextTokens] = useState<string[]>([]);
  const [fastMode, setFastMode] = useState(true);
  const [enableMcp, setEnableMcp] = useState(true);
  const activeReqIdRef = useRef<string | null>(null);
  const chatScrollRef = useRef<HTMLDivElement>(null);
  const streamTextBufRef = useRef("");
  const streamReasoningBufRef = useRef("");
  const streamFlushRafRef = useRef<number | null>(null);
  const lastAutoScrollAtRef = useRef(0);

  const clearStreamBuffers = useCallback(() => {
    if (streamFlushRafRef.current !== null) {
      window.cancelAnimationFrame(streamFlushRafRef.current);
      streamFlushRafRef.current = null;
    }
    streamTextBufRef.current = "";
    streamReasoningBufRef.current = "";
    setStreamText("");
    setStreamReasoning("");
  }, []);

  const scheduleStreamFlush = useCallback(() => {
    if (streamFlushRafRef.current !== null) return;
    streamFlushRafRef.current = window.requestAnimationFrame(() => {
      streamFlushRafRef.current = null;
      setStreamText(streamTextBufRef.current);
      setStreamReasoning(streamReasoningBufRef.current);
      const now = performance.now();
      if (now - lastAutoScrollAtRef.current >= 64) {
        lastAutoScrollAtRef.current = now;
        chatScrollRef.current?.scrollTo({
          top: chatScrollRef.current.scrollHeight,
          behavior: "auto",
        });
      }
    });
  }, []);

  // Clean Popovers & Modals (Zero Main-Screen Clutter)
  const [showHistoryPopover, setShowHistoryPopover] = useState(false);
  const [showEvolutionPopover, setShowEvolutionPopover] = useState(false);
  const [showContextMenu, setShowContextMenu] = useState(false);
  const [showModelsModal, setShowModelsModal] = useState(false);
  const [bootingLocalGpu, setBootingLocalGpu] = useState(false);
  const [voiceStatus, setVoiceStatus] = useState<VoiceStatus | null>(null);
  const [voiceBusy, setVoiceBusy] = useState(false);
  const voiceVisualRef = useRef<{ state: string; level: number }>({ state: "idle", level: 0 });
  const voiceStatusRef = useRef<VoiceStatus | null>(null);
  voiceStatusRef.current = voiceStatus;

  useEffect(() => {
    if (!darwinGraph) void refreshDarwin();
  }, [darwinGraph, refreshDarwin]);

  useEffect(() => {
    void refreshLocalLlm();
    void api.listAiSessions().then(setSessions).catch(() => {});
    void api
      .voiceGetStatus()
      .then((st) => {
        setVoiceStatus(st);
        voiceVisualRef.current.state = st.state;
      })
      .catch(() => {});
  }, [refreshLocalLlm]);

  useEffect(() => {
    if (localLlmStatus?.config) {
      setFastMode(localLlmStatus.config.fast_mode);
    }
  }, [localLlmStatus?.config?.fast_mode]);

  const nodes = darwinGraph?.nodes ?? [];
  const edges = darwinGraph?.edges ?? [];
  const constellations = darwinGraph?.constellations ?? [];
  const evolutionLog = darwinGraph?.evolution_log ?? [];
  const darwinSettings = darwinGraph?.settings ?? {
    ai_engine: "auto",
    auto_absorb: true,
    auto_evolve: true,
  };

  const nodesRef = useRef(nodes);
  nodesRef.current = nodes;
  const edgesRef = useRef(edges);
  edgesRef.current = edges;

  const isLocalReady = localLlmStatus?.state === "ready";
  const isCloudProvider = settings.ai_provider !== "local";
  const downloadedModelsCount = useMemo(
    () => localLlmModels.filter((m) => m.downloaded).length,
    [localLlmModels]
  );

  const bestLocalStandaloneModel = useMemo(() => {
    const standalone = localLlmModels.filter((m) => {
      const ln = m.file_name.toLowerCase();
      return m.downloaded && !ln.includes("mmproj") && !ln.includes("dflash");
    });
    return (
      standalone.find((m) => m.id === "ornith-1.5-9b-iq4xs") ??
      standalone.find((m) => m.id === "ornith-1.5-9b-q4km") ??
      standalone[0] ??
      null
    );
  }, [localLlmModels]);

  const isDflashInstalled = useMemo(
    () =>
      localLlmModels.some(
        (m) => m.downloaded && m.file_name.toLowerCase().includes("dflash")
      ),
    [localLlmModels]
  );

  const isDeadLocalCustomBridge =
    settings.ai_provider === "custom" &&
    (settings.ai_endpoint?.includes("127.0.0.1:8000") ||
      settings.ai_endpoint?.includes("localhost:8000"));

  const selectedNode: DarwinNode | null = useMemo(
    () => nodes.find((n) => n.id === selectedNodeId) ?? null,
    [nodes, selectedNodeId]
  );

  useEffect(() => {
    if (selectedNode) {
      setEditTitle(selectedNode.title);
      setEditContent(selectedNode.content);
      setEditConcepts(selectedNode.concepts.join(", "));
      void api.darwinTouchNode(selectedNode.id).catch(() => {});
    }
  }, [selectedNode?.id]);

  const filteredNodes = useMemo(() => {
    const q = searchTerm.trim().toLowerCase();
    return nodes.filter((n) => {
      if (constellationFilter !== "all" && n.constellation_id !== constellationFilter) return false;
      if (!q) return true;
      return (
        n.title.toLowerCase().includes(q) ||
        n.content.toLowerCase().includes(q) ||
        n.concepts.some((c) => c.toLowerCase().includes(q)) ||
        n.constellation_name.toLowerCase().includes(q)
      );
    });
  }, [constellationFilter, nodes, searchTerm]);

  const visibleNodeIdSet = useMemo(() => new Set(filteredNodes.map((n) => n.id)), [filteredNodes]);
  const filteredEdges = useMemo(
    () => edges.filter((e) => visibleNodeIdSet.has(e.source_id) && visibleNodeIdSet.has(e.target_id)),
    [edges, visibleNodeIdSet]
  );

  const selectedConnections = useMemo(() => {
    if (!selectedNode) return [];
    const nodeMap = new Map(nodes.map((n) => [n.id, n]));
    return edges
      .filter((e) => e.source_id === selectedNode.id || e.target_id === selectedNode.id)
      .map((e) => {
        const otherId = e.source_id === selectedNode.id ? e.target_id : e.source_id;
        return { edge: e, neighbor: nodeMap.get(otherId) ?? null };
      })
      .filter((x) => x.neighbor !== null);
  }, [edges, nodes, selectedNode]);

  const persistSession = useCallback(async (nextMessages: AiChatMessage[], sessionId: string | null) => {
    const firstUser = nextMessages.find((m) => m.role === "user");
    if (!firstUser) return;
    const title = firstUser.content.replace(/\s+/g, " ").trim().slice(0, 44) || "DARWIN Session";
    try {
      const saved = await api.saveAiSession(sessionId, title, nextMessages);
      setActiveSessionId(saved.id);
      const all = await api.listAiSessions();
      setSessions(all);
    } catch {
      // ignore non-critical persistence failure
    }
  }, []);

  // Live SSE Token Stream (rAF-Batched for Zero-Jank 60fps 3D Constellations!) + Tool Sync
  useEffect(() => {
    const unsubs = [
      api.onEvent<LlmStreamChunkEvent>("pulse://llm-stream-chunk", (ev) => {
        if (ev.request_id !== activeReqIdRef.current) return;
        if (ev.delta) streamTextBufRef.current += ev.delta;
        if (ev.reasoning_delta) streamReasoningBufRef.current += ev.reasoning_delta;
        scheduleStreamFlush();
      }),
      api.onEvent<{ request_id: string }>("pulse://llm-stream-reset", (ev) => {
        if (ev.request_id !== activeReqIdRef.current) return;
        clearStreamBuffers();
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
          if (streamFlushRafRef.current !== null) {
            window.cancelAnimationFrame(streamFlushRafRef.current);
            streamFlushRafRef.current = null;
          }
          streamTextBufRef.current = "";
          setStreamText("");

          // Live-illuminate 3D stars if DARWIN tools were invoked!
          const res = ev.trace.result as Record<string, unknown> | null | undefined;
          if (res && typeof res === "object") {
            const actNodes = Array.isArray(res.activated_node_ids)
              ? (res.activated_node_ids as string[])
              : [];
            const actEdges = Array.isArray(res.activated_edge_ids)
              ? (res.activated_edge_ids as string[])
              : [];
            if (actNodes.length > 0) {
              setActivatedNodeIds(actNodes);
              setActivatedEdgeIds(actEdges);
              setFlyToNodeId(actNodes[0]);
            }
            const createdNode = res.node as { id?: string } | undefined;
            if (createdNode?.id) {
              setActivatedNodeIds([createdNode.id]);
              setFlyToNodeId(createdNode.id);
            }
          }

          void refreshProductivity();
          void refreshStudio();
          if (ev.trace.tool_name.includes("darwin") || ev.trace.tool_name.includes("trend")) {
            void refreshDarwin();
          }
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
        clearStreamBuffers();
        setStreamTools([]);
        setLivePhase(null);
        const finalList = [...messagesRef.current, ev.message];
        setMessages(finalList);
        void persistSession(finalList, activeSessionIdRef.current);
        void refreshProductivity();
        void refreshStudio();
        void refreshDarwin();
        window.setTimeout(() => {
          chatScrollRef.current?.scrollTo({
            top: chatScrollRef.current.scrollHeight,
            behavior: "smooth",
          });
        }, 30);
      }),
    ];
    return () => {
      if (streamFlushRafRef.current !== null) {
        window.cancelAnimationFrame(streamFlushRafRef.current);
        streamFlushRafRef.current = null;
      }
      unsubs.forEach((p) => p.then((fn) => fn()).catch(() => {}));
    };
  }, [clearStreamBuffers, persistSession, refreshDarwin, refreshProductivity, refreshStudio, scheduleStreamFlush]);

  const handleSendPrompt = useCallback(
    async (overrideText?: string, sendOpts?: { voiceMode?: boolean }) => {
      const raw = (overrideText ?? input).trim();
      if (!raw || streaming) return;

      const isVoiceTurn = Boolean(
        sendOpts?.voiceMode || voiceStatusRef.current?.mode === "live"
      );

      const missingPins = pinnedContextTokens.filter(
        (tok) => !raw.toLowerCase().includes(tok.toLowerCase())
      );
      const content =
        missingPins.length > 0 && !overrideText ? `${missingPins.join(" ")} ${raw}` : raw;

      // Immediately resonate the 3D floating constellation with the user's question!
      const resonance = resonateConstellationForText(content, nodesRef.current, edgesRef.current);
      if (resonance.nodeIds.length > 0) {
        setActivatedNodeIds(resonance.nodeIds);
        setActivatedEdgeIds(resonance.edgeIds);
        if (resonance.topNodeId) setFlyToNodeId(resonance.topNodeId);
      }

      const userMsg: AiChatMessage = {
        role: "user",
        content,
        timestamp: new Date().toISOString(),
      };
      const nextHistory = [...messagesRef.current, userMsg];
      const reqId = `darwin-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
      activeReqIdRef.current = reqId;
      setMessages(nextHistory);
      setInput("");
      setShowContextMenu(false);
      setStreaming(true);
      clearStreamBuffers();
      setStreamTools([]);
      setLivePhase({
        request_id: reqId,
        phase: "assembling_context",
        detail: "Assembling live Pulse & DARWIN context...",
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
        // Auto-wake Local GPU model seamlessly if Local GPU is selected and currently in Standby!
        if (settings.ai_provider === "local" && !isLocalReady) {
          if (bestLocalStandaloneModel) {
            setLivePhase({
              request_id: reqId,
              phase: "assembling_context",
              detail: `Booting ${bestLocalStandaloneModel.name}${isDflashInstalled ? " + DFlash" : ""} on GPU...`,
              round: 1,
              max_rounds: 6,
            });
            await api.startLocalLlmModel(bestLocalStandaloneModel.id);
            await refreshLocalLlm();
          } else {
            throw new Error(
              "No local GGUF model downloaded yet. Open Models to download Ornith-1.5 9B Turbo (IQ4_XS) or switch to a Cloud API."
            );
          }
        }

        const resolvedMsg = await api.aiChatStream(nextHistory, enableMcp, {
          fastMode,
          requestId: reqId,
          providerOverride: settings.ai_provider,
          modelOverride: settings.ai_provider === "local" ? undefined : settings.ai_model,
          voiceMode: isVoiceTurn,
        });
        if (activeReqIdRef.current === reqId) {
          activeReqIdRef.current = null;
          setStreaming(false);
          clearStreamBuffers();
          setStreamTools([]);
          setLivePhase(null);
          const finalList = [...messagesRef.current, resolvedMsg];
          setMessages(finalList);
          void persistSession(finalList, activeSessionIdRef.current);
          void refreshProductivity();
          void refreshStudio();
          void refreshDarwin();
        }
      } catch (err) {
        if (activeReqIdRef.current === reqId) {
          activeReqIdRef.current = null;
          setStreaming(false);
          clearStreamBuffers();
          setStreamTools([]);
          setLivePhase(null);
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
    [
      bestLocalStandaloneModel,
      clearStreamBuffers,
      enableMcp,
      fastMode,
      input,
      isDflashInstalled,
      isLocalReady,
      persistSession,
      pinnedContextTokens,
      refreshDarwin,
      refreshLocalLlm,
      refreshProductivity,
      refreshStudio,
      settings.ai_model,
      settings.ai_provider,
      streaming,
    ]
  );

  // Consume prompts dispatched from Ctrl+K, Trends Radar, Browser Scraper, Task Drawer, or Storyboard
  useEffect(() => {
    if (!pendingAiPrompt || streaming) return;
    const text = pendingAiPrompt;
    clearPendingAiPrompt();
    void handleSendPrompt(text);
  }, [pendingAiPrompt, streaming, clearPendingAiPrompt, handleSendPrompt]);

  // DARWIN Live Voice Link Event Listeners (amplitude updates bypass React state via ref for 60fps!)
  const handleSendPromptRef = useRef(handleSendPrompt);
  handleSendPromptRef.current = handleSendPrompt;

  useEffect(() => {
    const unsubs = [
      api.onEvent<VoiceStatus>("pulse://voice-state", (st) => {
        setVoiceStatus(st);
        voiceVisualRef.current.state = st.state;
        if (st.state === "idle" || st.state === "standby") {
          voiceVisualRef.current.level = 0;
        }
      }),
      api.onEvent<VoiceAmplitudeEvent>("pulse://voice-amplitude", (ev) => {
        voiceVisualRef.current = { state: ev.state, level: ev.level };
      }),
      api.onEvent<VoiceTranscriptEvent>("pulse://voice-transcript", (ev) => {
        const spoken = (ev.text ?? "").trim();
        if (!spoken) return;
        if (ev.auto_send) {
          void handleSendPromptRef.current(spoken, { voiceMode: true });
        } else {
          setInput((prev) => (prev.trim() ? `${prev.trim()} ${spoken}` : spoken));
        }
      }),
      api.onEvent<{ keyword?: string }>("pulse://voice-wake", () => {
        voiceVisualRef.current = { state: "listening", level: 0.85 };
      }),
    ];
    return () => {
      unsubs.forEach((p) => p.then((fn) => fn()).catch(() => {}));
    };
  }, []);

  const voicePackReady = Boolean(voiceStatus?.pack_installed && voiceStatus?.whisper_installed);
  const voiceIsLive = voiceStatus?.mode === "live";
  const voiceIsStandby = voiceStatus?.mode === "wake_standby";
  const voiceIsDictation = voiceStatus?.mode === "dictation";
  const voiceIsActive = Boolean(voiceStatus && voiceStatus.mode !== "off");

  const handleToggleVoiceLink = useCallback(async () => {
    if (voiceBusy) return;
    setVoiceBusy(true);
    try {
      const current = voiceStatusRef.current ?? (await api.voiceGetStatus());
      if (!current.pack_installed || !current.whisper_installed) {
        pushToast(
          "Installing DARWIN CPU Voice Pack (~350 MB, 0 MB GPU VRAM)...",
          "info"
        );
        const installed = await api.voiceInstallPack();
        setVoiceStatus(installed);
        pushToast("DARWIN Voice Pack ready! Activating Live Voice Link...", "success");
        const live = await api.voiceSetMode("live");
        setVoiceStatus(live);
        return;
      }
      const nextMode = current.mode === "live" ? "off" : "live";
      const updated = await api.voiceSetMode(nextMode);
      setVoiceStatus(updated);
      if (nextMode === "live") {
        pushToast(
          `Voice Link live (${updated.config.voice_id === "bm_george" ? "George" : updated.config.voice_id} · 0 MB VRAM) — speak anytime or say "${updated.config.wake_phrase}"`,
          "success"
        );
      }
    } catch (err) {
      pushToast(`Voice Link error: ${String(err)}`, "error");
    } finally {
      setVoiceBusy(false);
    }
  }, [pushToast, voiceBusy]);

  const handleQuickDictate = useCallback(async () => {
    if (voiceBusy) return;
    setVoiceBusy(true);
    try {
      const current = voiceStatusRef.current ?? (await api.voiceGetStatus());
      if (!current.pack_installed || !current.whisper_installed) {
        pushToast("Installing DARWIN CPU Voice Pack (~350 MB, 0 MB GPU VRAM)...", "info");
        const installed = await api.voiceInstallPack();
        setVoiceStatus(installed);
      }
      const nextMode = current.mode === "dictation" ? "off" : "dictation";
      const updated = await api.voiceSetMode(nextMode);
      setVoiceStatus(updated);
    } catch (err) {
      pushToast(`Dictation error: ${String(err)}`, "error");
    } finally {
      setVoiceBusy(false);
    }
  }, [pushToast, voiceBusy]);

  const switchToLocalGpuAndBoot = useCallback(async () => {
    setBootingLocalGpu(true);
    try {
      const targetModel = bestLocalStandaloneModel;
      await updateSettings({
        ai_provider: "local",
        ai_model: targetModel?.name ?? PROVIDER_DEFAULTS.local,
      });
      await api
        .darwinUpdateSettings({ ...darwinSettings, ai_engine: "auto" })
        .catch(() => {});

      if (!isLocalReady && targetModel) {
        pushToast(
          `Booting ${targetModel.name}${isDflashInstalled ? " + DFlash" : ""} onto GPU...`,
          "info"
        );
        const st = await api.startLocalLlmModel(targetModel.id);
        await refreshLocalLlm();
        pushToast(
          `Local GPU ready: ${st.active_model_name ?? targetModel.name}${st.spec_accelerator ? ` (${st.spec_accelerator})` : ""}!`,
          "success"
        );
      } else if (!targetModel) {
        setShowModelsModal(true);
      }
      await refreshDarwin();
    } catch (err) {
      pushToast(`Could not boot Local GPU: ${String(err)}`, "error");
    } finally {
      setBootingLocalGpu(false);
    }
  }, [
    bestLocalStandaloneModel,
    darwinSettings,
    isDflashInstalled,
    isLocalReady,
    pushToast,
    refreshDarwin,
    refreshLocalLlm,
    updateSettings,
  ]);

  const handleProviderChange = async (provider: typeof settings.ai_provider) => {
    if (provider === "local") {
      await switchToLocalGpuAndBoot();
      return;
    }
    const nextModel = PROVIDER_DEFAULTS[provider] ?? settings.ai_model;
    await updateSettings({ ai_provider: provider, ai_model: nextModel });
    // Keep DARWIN Evolution AI engine synced automatically with the active chat brain
    await api.darwinUpdateSettings({ ...darwinSettings, ai_engine: provider }).catch(() => {});
    await refreshDarwin();
  };

  const handleSelectNode = useCallback((id: string | null) => {
    setSelectedNodeId(id);
  }, []);

  const handlePinNodePosition = useCallback((id: string, x: number, y: number) => {
    void api.darwinUpdateNode({ id, x, y, pinned: true }).catch(() => {});
  }, []);

  const handleAbsorbEcosystem = async () => {
    setSyncingEco(true);
    try {
      const res = await api.darwinAbsorbEcosystem();
      await refreshDarwin();
      pushToast(
        `DARWIN absorbed ${res.absorbed} new star(s) & wired ${res.synapses_forged} synapses!`,
        "success"
      );
    } catch (err) {
      pushToast(`Sync error: ${String(err)}`, "error");
    } finally {
      setSyncingEco(false);
    }
  };

  const handleEvolve = async (useAi: boolean) => {
    setEvolving(true);
    try {
      pushToast(
        useAi
          ? `Evolving DARWIN to Gen ${(darwinGraph?.generation ?? 1) + 1}...`
          : "Running Fast Rust Synaptic Pass...",
        "info"
      );
      const engine = settings.ai_provider === "local" ? "auto" : settings.ai_provider;
      const ev = await api.darwinEvolve(useAi, engine);
      await refreshDarwin();
      pushToast(
        `Evolved to Gen ${ev.generation}: +${ev.syntheses_born} syntheses, +${ev.synapses_forged} synapses`,
        "success"
      );
    } catch (err) {
      pushToast(`Evolution error: ${String(err)}`, "error");
    } finally {
      setEvolving(false);
    }
  };

  const handleAbsorbThought = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!absTitle.trim() && !absContent.trim()) return;
    setAbsorbing(true);
    try {
      const star = await api.darwinAbsorbThought({
        title: absTitle.trim(),
        content: absContent.trim(),
        kind: absKind,
        run_ai_enrich: absAiEnrich,
        ai_engine: settings.ai_provider === "local" ? "auto" : settings.ai_provider,
      });
      await refreshDarwin();
      setAbsTitle("");
      setAbsContent("");
      setShowAbsorbBar(false);
      setSelectedNodeId(star.id);
      setFlyToNodeId(star.id);
      setActivatedNodeIds([star.id]);
      pushToast(`Ignited "${star.title}" in ${star.constellation_name}!`, "success");
    } catch (err) {
      pushToast(`Could not absorb star: ${String(err)}`, "error");
    } finally {
      setAbsorbing(false);
    }
  };

  const handleSaveStarEdits = async () => {
    if (!selectedNode) return;
    setSavingStar(true);
    try {
      const concepts = editConcepts
        .split(",")
        .map((c) => c.trim())
        .filter(Boolean);
      await api.darwinUpdateNode({
        id: selectedNode.id,
        title: editTitle.trim() || selectedNode.title,
        content: editContent,
        concepts,
      });
      await refreshDarwin();
      pushToast("Star updated & 3D synapses re-wired!", "success");
    } catch (err) {
      pushToast(`Update failed: ${String(err)}`, "error");
    } finally {
      setSavingStar(false);
    }
  };

  const constellationSelectOptions: HoloSelectOption[] = useMemo(
    () => [
      { value: "all", label: "All Sectors", dotColor: "#22D3EE", meta: nodes.length },
      ...constellations.map((c) => ({
        value: c.id,
        label: c.name,
        dotColor: c.color,
        meta: c.star_count,
      })),
    ],
    [constellations, nodes.length]
  );

  const starKindOptions: HoloSelectOption[] = useMemo(
    () => [
      { value: "thought", label: "Thought", dotColor: DARWIN_KIND_COLORS.thought.color },
      { value: "note", label: "Note", dotColor: DARWIN_KIND_COLORS.note.color },
      { value: "synthesis", label: "Insight", dotColor: DARWIN_KIND_COLORS.synthesis.color },
      { value: "goal", label: "Goal", dotColor: DARWIN_KIND_COLORS.goal.color },
    ],
    []
  );

  const linkTargetOptions: HoloSelectOption[] = useMemo(() => {
    if (!selectedNode) return [];
    return [
      { value: "", label: "Connect to star..." },
      ...nodes
        .filter((n) => n.id !== selectedNode.id)
        .slice(0, 60)
        .map((n) => ({
          value: n.id,
          label: n.title,
          dotColor: DARWIN_KIND_COLORS[n.kind]?.color ?? "#94A3B8",
        })),
    ];
  }, [nodes, selectedNode]);

  const linkRelationOptions: HoloSelectOption[] = useMemo(
    () => [
      { value: "amplifies", label: "amplifies", dotColor: "#34D399" },
      { value: "evolves_from", label: "evolves", dotColor: "#22D3EE" },
      { value: "causal", label: "causal", dotColor: "#818CF8" },
      { value: "contradicts", label: "conflicts", dotColor: "#FB7185" },
    ],
    []
  );

  const providerSelectOptions: HoloSelectOption[] = useMemo(
    () => [
      {
        value: "local",
        label: isLocalReady
          ? `Local · ${localLlmStatus?.active_model_name ?? "GPU"}`
          : "Local GPU (Load Model)",
        dotColor: isLocalReady ? "#34D399" : "#64748B",
        meta:
          isLocalReady && localLlmStatus?.spec_accelerator?.toLowerCase().includes("dflash")
            ? "DFLASH"
            : isLocalReady
              ? "LIVE"
              : "GPU",
      },
      { value: "gemini", label: "Gemini API", dotColor: "#22D3EE", meta: "API" },
      { value: "anthropic", label: "Claude API", dotColor: "#F59E0B", meta: "API" },
      { value: "openai", label: "OpenAI API", dotColor: "#10B981", meta: "API" },
      { value: "openrouter", label: "OpenRouter", dotColor: "#A78BFA", meta: "API" },
      { value: "deepseek", label: "DeepSeek", dotColor: "#38BDF8", meta: "API" },
      { value: "groq", label: "Groq", dotColor: "#FB923C", meta: "FAST" },
      { value: "ollama", label: "Ollama", dotColor: "#94A3B8", meta: "LOCAL" },
      {
        value: "custom",
        label: settings.ai_model?.toLowerCase().includes("nvfp4")
          ? "NVFP4 · vLLM Bridge"
          : "Custom / vLLM NVFP4",
        dotColor: "#2DD4BF",
        meta: "OAI",
      },
    ],
    [isLocalReady, localLlmStatus?.active_model_name, localLlmStatus?.spec_accelerator, settings.ai_model]
  );

  return (
    <div className="h-full w-full flex overflow-hidden relative" style={{ backgroundColor: "#03060E" }}>
      {/* LEFT STAGE: FULL-BLEED 3D FLOATING LIVING CONSTELLATIONS */}
      <div className="flex-1 min-w-0 h-full relative overflow-hidden">
        <ConstellationCanvas
          nodes={filteredNodes}
          edges={filteredEdges}
          constellations={constellations}
          selectedNodeId={selectedNodeId}
          activatedNodeIds={activatedNodeIds}
          activatedEdgeIds={activatedEdgeIds}
          flyToNodeId={flyToNodeId}
          inferenceActive={streaming}
          voiceVisualRef={voiceVisualRef}
          onSelectNode={handleSelectNode}
          onPinNodePosition={handlePinNodePosition}
        />

        {/* FLOATING HOLOGRAPHIC VOICE LINK HUD (Bottom-Center of 3D Constellation, 0 MB GPU VRAM) */}
        <AnimatePresence>
          {(voiceIsActive || voiceStatus?.downloading) && (
            <motion.div
              key="darwin-voice-hud"
              initial={{ opacity: 0, y: 16, scale: 0.96 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: 12, scale: 0.96 }}
              transition={springs.snappy}
              className="absolute bottom-14 left-1/2 -translate-x-1/2 z-20 flex items-center gap-2.5 px-3.5 py-2 rounded-2xl border backdrop-blur-2xl shadow-2xl"
              style={{
                backgroundColor: "rgba(4, 15, 25, 0.9)",
                borderColor:
                  voiceStatus?.state === "speaking"
                    ? "rgba(52, 211, 153, 0.55)"
                    : voiceStatus?.state === "listening"
                      ? "rgba(34, 211, 238, 0.6)"
                      : "rgba(34, 211, 238, 0.3)",
                boxShadow:
                  voiceStatus?.state === "speaking"
                    ? "0 0 28px rgba(52, 211, 153, 0.22)"
                    : "0 0 28px rgba(34, 211, 238, 0.18)",
              }}
            >
              {voiceStatus?.downloading ? (
                <div className="flex items-center gap-2.5 min-w-[260px]">
                  <Download className="w-3.5 h-3.5 text-cyan-400 animate-bounce shrink-0" />
                  <div className="flex-1 min-w-0">
                    <div className="flex items-center justify-between text-[10.5px] font-medium text-cyan-100">
                      <span className="truncate">{voiceStatus.download_stage ?? "Installing Voice Pack..."}</span>
                      <span className="font-mono text-cyan-300 ml-2">
                        {Math.round(voiceStatus.download_percent)}%
                      </span>
                    </div>
                    <div className="h-1 mt-1 rounded-full bg-slate-800 overflow-hidden">
                      <div
                        className="h-full bg-gradient-to-r from-cyan-400 to-emerald-400 transition-all duration-200"
                        style={{ width: `${Math.max(4, Math.min(100, voiceStatus.download_percent))}%` }}
                      />
                    </div>
                  </div>
                </div>
              ) : (
                <>
                  {/* Pulsing Holographic Status Dot + Animated Voice Bars */}
                  <div className="flex items-center gap-2">
                    <span
                      className={`w-2 h-2 rounded-full ${
                        voiceStatus?.muted
                          ? "bg-rose-400"
                          : voiceStatus?.state === "speaking"
                            ? "bg-emerald-400 animate-pulse"
                            : voiceStatus?.state === "listening"
                              ? "bg-cyan-400 animate-pulse"
                              : voiceStatus?.state === "transcribing" || voiceStatus?.state === "thinking"
                                ? "bg-sky-400 animate-ping"
                                : "bg-cyan-500/70"
                      }`}
                    />
                    <div className="flex items-end gap-[2px] h-3.5">
                      {[0.45, 0.9, 0.65, 1.0, 0.55].map((h, i) => {
                        const activeWave =
                          !voiceStatus?.muted &&
                          (voiceStatus?.state === "speaking" ||
                            voiceStatus?.state === "listening" ||
                            voiceStatus?.state === "transcribing");
                        return (
                          <span
                            key={i}
                            className={`w-[2.5px] rounded-full transition-all ${
                              activeWave ? "animate-pulse" : ""
                            }`}
                            style={{
                              height: activeWave ? `${Math.round(h * 13)}px` : "4px",
                              animationDelay: `${i * 95}ms`,
                              backgroundColor:
                                voiceStatus?.state === "speaking"
                                  ? "#34D399"
                                  : voiceStatus?.muted
                                    ? "#FB7185"
                                    : "#22D3EE",
                            }}
                          />
                        );
                      })}
                    </div>
                    <div className="text-[11px] font-medium text-cyan-50 whitespace-nowrap">
                      {voiceStatus?.muted
                        ? "Mic Muted"
                        : voiceStatus?.mode === "dictation"
                          ? voiceStatus.state === "transcribing"
                            ? "Transcribing dictation..."
                            : "Dictating to input..."
                          : voiceStatus?.state === "speaking"
                            ? "DARWIN Speaking"
                            : voiceStatus?.state === "transcribing"
                              ? "Transcribing..."
                              : voiceStatus?.state === "thinking"
                                ? "Thinking..."
                                : voiceStatus?.state === "standby"
                                  ? `Say "${voiceStatus.config.wake_phrase}"`
                                  : "Listening..."}
                    </div>
                    <span className="hidden sm:inline-block px-1.5 py-0.5 rounded-md font-mono text-[9px] text-emerald-300/90 bg-emerald-500/10 border border-emerald-500/25">
                      0 MB VRAM
                    </span>
                  </div>

                  {/* Quick Voice Link Controls */}
                  <div className="flex items-center gap-1 pl-1.5 border-l border-slate-700/60">
                    {(voiceStatus?.speaking || streaming) && (
                      <button
                        type="button"
                        onClick={() => void api.voiceInterrupt()}
                        className="h-6 px-2 rounded-lg text-[10px] font-semibold bg-amber-500/20 text-amber-300 border border-amber-400/35 hover:bg-amber-500/30 flex items-center gap-1 cursor-pointer"
                        title="Interrupt DARWIN immediately (or just start speaking to barge-in)"
                      >
                        <VolumeX className="w-3 h-3" />
                        Interrupt
                      </button>
                    )}

                    <button
                      type="button"
                      onClick={() =>
                        void api.voiceSetMuted(!(voiceStatus?.muted ?? false)).then(setVoiceStatus)
                      }
                      className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer transition-colors"
                      style={{ color: voiceStatus?.muted ? "#FB7185" : "#67E8F9" }}
                      title={voiceStatus?.muted ? "Unmute microphone" : "Mute microphone"}
                    >
                      {voiceStatus?.muted ? (
                        <MicOff className="w-3.5 h-3.5" />
                      ) : (
                        <Mic className="w-3.5 h-3.5" />
                      )}
                    </button>

                    {voiceStatus?.mode !== "dictation" && (
                      <button
                        type="button"
                        onClick={() =>
                          void api
                            .voiceSetMode(voiceIsStandby ? "live" : "wake_standby")
                            .then(setVoiceStatus)
                        }
                        className="h-6 px-2 rounded-lg text-[10px] font-medium border border-cyan-500/25 text-cyan-200 hover:bg-cyan-500/15 cursor-pointer"
                        title={
                          voiceIsStandby
                            ? "Wake immediately and listen now"
                            : `Switch to low-CPU "${voiceStatus?.config.wake_phrase ?? "Hey Darwin"}" standby`
                        }
                      >
                        {voiceIsStandby ? "Listen Now" : "Standby"}
                      </button>
                    )}

                    <button
                      type="button"
                      onClick={() => void api.voiceSetMode("off").then(setVoiceStatus)}
                      className="p-1 rounded-lg hover:bg-rose-500/20 text-slate-400 hover:text-rose-300 cursor-pointer transition-colors"
                      title="Disconnect Voice Link (frees 100% mic/audio CPU)"
                    >
                      <X className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </>
              )}
            </motion.div>
          )}
        </AnimatePresence>

        {/* TOP-LEFT MINIMAL SEARCH & SECTOR PILL */}
        <div
          className="absolute top-3 left-3 z-10 flex items-center gap-1.5 p-1 rounded-2xl border backdrop-blur-xl shadow-lg"
          style={{
            backgroundColor: "rgba(5, 9, 20, 0.8)",
            borderColor: "rgba(148, 163, 184, 0.18)",
          }}
        >
          <div className="flex items-center gap-1.5 px-2 h-7">
            <Search className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
            <input
              value={searchTerm}
              onChange={(e) => setSearchTerm(e.target.value)}
              placeholder="Find star..."
              className="w-32 sm:w-40 bg-transparent text-[11.5px] text-slate-100 outline-none placeholder:text-slate-500"
            />
            {searchTerm && (
              <button
                type="button"
                onClick={() => setSearchTerm("")}
                className="text-slate-400 hover:text-white cursor-pointer"
              >
                <X className="w-3 h-3" />
              </button>
            )}
          </div>
          {constellations.length > 0 && (
            <>
              <span className="h-4 w-[1px] bg-cyan-400/20" />
              <HoloSelect
                value={constellationFilter}
                options={constellationSelectOptions}
                onChange={setConstellationFilter}
                size="sm"
                menuMinWidth={240}
                className="max-w-[190px]"
                title="Filter by 3D Constellation Sector"
                ariaLabel="Filter by 3D Constellation Sector"
              />
            </>
          )}
        </div>

        {/* TOP-RIGHT MINIMAL GALAXY ACTIONS */}
        <div
          className="absolute top-3 right-3 z-10 flex items-center gap-1 p-1 rounded-2xl border backdrop-blur-xl shadow-lg"
          style={{
            backgroundColor: "rgba(5, 9, 20, 0.8)",
            borderColor: "rgba(52, 211, 153, 0.22)",
          }}
        >
          <button
            type="button"
            onClick={() => setShowAbsorbBar((v) => !v)}
            className="h-7 px-2.5 rounded-xl text-[11px] font-semibold flex items-center gap-1 cursor-pointer hover:bg-white/10 text-cyan-300 transition-colors"
            style={{ backgroundColor: showAbsorbBar ? "rgba(34,211,238,0.16)" : "transparent" }}
            title="Ignite a new thought or Markdown star directly in 3D space"
          >
            <Plus className="w-3.5 h-3.5" />
            Star
          </button>
          <button
            type="button"
            disabled={syncingEco}
            onClick={() => void handleAbsorbEcosystem()}
            className="h-7 px-2.5 rounded-xl text-[11px] font-medium flex items-center gap-1 cursor-pointer hover:bg-white/10 text-slate-200 disabled:opacity-45 transition-colors"
            title="Absorb all Notes, Trends, Goals, Tasks, Storyboards & Captions from Pulse"
          >
            <RefreshCw className={`w-3 h-3 ${syncingEco ? "animate-spin text-cyan-400" : ""}`} />
            Sync
          </button>
          <button
            type="button"
            disabled={evolving}
            onClick={() => void handleEvolve(true)}
            className="holo-cta h-7 px-3 rounded-xl text-[11px] font-bold flex items-center gap-1 cursor-pointer disabled:opacity-55"
            title="Run DARWIN Evolution: wire 3D synapses, prune noise & synthesize new Superstars"
          >
            <Sparkles className={`w-3 h-3 ${evolving ? "animate-spin" : ""}`} />
            {evolving ? "Evolving..." : "Evolve"}
          </button>
        </div>

        {/* FLOATING INSTANT ABSORB STAR CARD */}
        <AnimatePresence>
          {showAbsorbBar && (
            <motion.form
              initial={{ opacity: 0, y: -8, scale: 0.98 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: -8, scale: 0.98 }}
              transition={springs.snappy}
              onSubmit={(e) => void handleAbsorbThought(e)}
              className="absolute top-14 left-1/2 -translate-x-1/2 z-20 w-[min(440px,92%)] p-3.5 rounded-2xl border backdrop-blur-xl shadow-2xl space-y-2.5"
              style={{
                backgroundColor: "rgba(6, 11, 24, 0.95)",
                borderColor: "rgba(34, 211, 238, 0.42)",
              }}
            >
              <div className="flex items-center justify-between">
                <span className="text-[12px] font-bold text-cyan-300 flex items-center gap-1.5">
                  <Sparkles className="w-3.5 h-3.5" />
                  New 3D Knowledge Star
                </span>
                <button
                  type="button"
                  onClick={() => setShowAbsorbBar(false)}
                  className="text-slate-400 hover:text-white cursor-pointer"
                >
                  <X className="w-3.5 h-3.5" />
                </button>
              </div>
              <div className="flex gap-2">
                <input
                  autoFocus
                  value={absTitle}
                  onChange={(e) => setAbsTitle(e.target.value)}
                  placeholder="Title (e.g. Q2 Launch Thesis)"
                  className="flex-1 h-8 px-2.5 rounded-xl border text-[12px] bg-slate-950/90 text-slate-100 outline-none"
                  style={{ borderColor: "rgba(148,163,184,0.22)" }}
                />
                <HoloSelect
                  value={absKind}
                  options={starKindOptions}
                  onChange={setAbsKind}
                  size="sm"
                  align="right"
                  menuMinWidth={155}
                  className="h-8 min-w-[106px]"
                  title="Star Archetype"
                  ariaLabel="Star Archetype"
                />
              </div>
              <AutoGrowTextarea
                minRows={2}
                maxHeight={140}
                value={absContent}
                onChange={(e) => setAbsContent(e.target.value)}
                placeholder="Write Markdown notes or connect existing stars with [[Star Title]]..."
                className="w-full p-2.5 rounded-xl border text-[12px] bg-slate-950/90 text-slate-100 outline-none"
                style={{ borderColor: "rgba(148,163,184,0.22)" }}
              />
              <div className="flex items-center justify-between gap-2">
                <label className="flex items-center gap-1.5 text-[11px] text-slate-300 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={absAiEnrich}
                    onChange={(e) => setAbsAiEnrich(e.target.checked)}
                    className="accent-emerald-400"
                  />
                  AI Distill Concepts
                </label>
                <button
                  type="submit"
                  disabled={absorbing || (!absTitle.trim() && !absContent.trim())}
                  className="px-3.5 py-1.5 rounded-xl text-[11.5px] font-bold cursor-pointer disabled:opacity-45"
                  style={{ backgroundColor: "#22D3EE", color: "#031318" }}
                >
                  {absorbing ? "Igniting..." : "Ignite Star"}
                </button>
              </div>
            </motion.form>
          )}
        </AnimatePresence>

        {/* SLIDE-OVER FLOATING STAR INSPECTOR (APPEARS ONLY WHEN A 3D STAR IS CLICKED!) */}
        <AnimatePresence>
          {selectedNode && (
            <motion.div
              key={selectedNode.id}
              initial={{ opacity: 0, x: -24 }}
              animate={{ opacity: 1, x: 0 }}
              exit={{ opacity: 0, x: -24 }}
              transition={springs.panel}
              className="absolute top-14 left-3 bottom-3 z-20 w-[min(350px,calc(100%-24px))] rounded-2xl border backdrop-blur-xl shadow-2xl flex flex-col overflow-hidden"
              style={{
                backgroundColor: "rgba(7, 11, 23, 0.94)",
                borderColor: "rgba(52, 211, 153, 0.28)",
                boxShadow: "0 20px 52px rgba(0, 0, 0, 0.7)",
              }}
            >
              {/* Inspector Header */}
              <div
                className="px-3 py-2.5 border-b flex items-center justify-between gap-2 shrink-0"
                style={{ borderColor: "rgba(148, 163, 184, 0.14)" }}
              >
                <div className="flex items-center gap-1.5 min-w-0">
                  <span
                    className="px-2 py-0.5 rounded-md text-[9.5px] font-bold uppercase shrink-0"
                    style={{
                      backgroundColor: `${DARWIN_KIND_COLORS[selectedNode.kind]?.color ?? "#94A3B8"}22`,
                      color: DARWIN_KIND_COLORS[selectedNode.kind]?.color ?? "#94A3B8",
                    }}
                  >
                    {DARWIN_KIND_COLORS[selectedNode.kind]?.label ?? selectedNode.kind}
                  </span>
                  <span className="text-[10px] font-mono text-slate-400 truncate">
                    {selectedNode.constellation_name} · G{selectedNode.evolution_gen}
                  </span>
                </div>
                <div className="flex items-center gap-1 shrink-0">
                  <button
                    type="button"
                    onClick={async () => {
                      try {
                        await api.darwinUpdateNode({ id: selectedNode.id, pinned: !selectedNode.pinned });
                        await refreshDarwin();
                      } catch (err) {
                        pushToast(`Could not update pin: ${String(err)}`, "error");
                      }
                    }}
                    className="p-1 rounded-lg hover:bg-white/10 cursor-pointer"
                    style={{ color: selectedNode.pinned ? "#22D3EE" : "#94A3B8" }}
                    title={selectedNode.pinned ? "Unpin star" : "Pin star"}
                  >
                    <Pin className="w-3.5 h-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={async () => {
                      try {
                        await api.darwinDeleteNode(selectedNode.id);
                        setSelectedNodeId(null);
                        await refreshDarwin();
                        pushToast("Deleted star", "info");
                      } catch (err) {
                        pushToast(`Could not delete star: ${String(err)}`, "error");
                      }
                    }}
                    className="p-1 rounded-lg hover:bg-rose-500/15 text-slate-400 hover:text-rose-400 cursor-pointer"
                    title="Delete star"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => setSelectedNodeId(null)}
                    className="p-1 rounded-lg hover:bg-white/10 text-slate-400 hover:text-white cursor-pointer"
                    title="Close inspector"
                  >
                    <X className="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>

              {/* Inspector Body */}
              <div className="flex-1 overflow-y-auto p-3 space-y-3">
                {selectedNode.evolved_summary && (
                  <div
                    className="p-2.5 rounded-xl border space-y-1"
                    style={{ backgroundColor: "rgba(52,211,153,0.08)", borderColor: "rgba(52,211,153,0.28)" }}
                  >
                    <div className="text-[9.5px] font-bold text-emerald-300 flex items-center gap-1 uppercase tracking-wider">
                      <Dna className="w-3 h-3" />
                      Evolved Takeaway
                    </div>
                    <p className="text-[11px] text-slate-200 leading-relaxed">
                      {selectedNode.evolved_summary}
                    </p>
                  </div>
                )}

                <div className="space-y-2">
                  <input
                    value={editTitle}
                    onChange={(e) => setEditTitle(e.target.value)}
                    className="w-full px-2.5 py-1.5 rounded-xl border text-[12.5px] font-bold bg-slate-950/80 text-slate-100 outline-none"
                    style={{ borderColor: "rgba(148,163,184,0.2)" }}
                  />
                  <AutoGrowTextarea
                    minRows={4}
                    maxHeight={220}
                    value={editContent}
                    onChange={(e) => setEditContent(e.target.value)}
                    placeholder="Markdown notes or [[Star Title]] links..."
                    className="w-full p-2.5 rounded-xl border text-[11.5px] font-mono bg-slate-950/80 text-slate-200 outline-none"
                    style={{ borderColor: "rgba(148,163,184,0.2)" }}
                  />
                  <input
                    value={editConcepts}
                    onChange={(e) => setEditConcepts(e.target.value)}
                    placeholder="Concepts (comma separated)"
                    className="w-full h-7 px-2.5 rounded-lg border text-[10.5px] font-mono bg-slate-950/80 text-cyan-300 outline-none"
                    style={{ borderColor: "rgba(148,163,184,0.2)" }}
                  />

                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      disabled={savingStar}
                      onClick={() => void handleSaveStarEdits()}
                      className="flex-1 py-1.5 rounded-xl text-[11px] font-semibold flex items-center justify-center gap-1 cursor-pointer"
                      style={{ backgroundColor: "#22D3EE", color: "#031318" }}
                    >
                      <Check className="w-3.5 h-3.5" />
                      {savingStar ? "Saving..." : "Save"}
                    </button>
                    <button
                      type="button"
                      disabled={streaming}
                      onClick={() =>
                        void handleSendPrompt(
                          `Analyze my DARWIN star "${selectedNode.title}" (${selectedNode.constellation_name}) and its connected synapses. Content: ${(selectedNode.evolved_summary || selectedNode.content).slice(0, 400)}. What insights or concrete next actions should I take?`
                        )
                      }
                      className="px-2.5 py-1.5 rounded-xl border text-[11px] font-semibold text-emerald-300 hover:bg-emerald-500/15 cursor-pointer flex items-center gap-1 disabled:opacity-40"
                      style={{ borderColor: "rgba(52,211,153,0.4)" }}
                      title="Ask DARWIN about this star in the chat"
                    >
                      <Sparkles className="w-3 h-3" />
                      Ask DARWIN
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        void handoffToTask({
                          title: `Act on: ${selectedNode.title}`,
                          notesMd: selectedNode.evolved_summary || selectedNode.content,
                          horizon: "today",
                        })
                      }
                      className="p-1.5 rounded-xl border hover:bg-white/10 text-amber-300 cursor-pointer"
                      style={{ borderColor: "rgba(148,163,184,0.2)" }}
                      title="Create Today task"
                    >
                      <ListTodo className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>

                {/* Quick Synapse Linker */}
                <div className="space-y-1.5 pt-1 border-t" style={{ borderColor: "rgba(148,163,184,0.12)" }}>
                  <div className="text-[10px] font-semibold uppercase tracking-wider text-slate-400 flex items-center justify-between">
                    <span>Synapses ({selectedConnections.length})</span>
                  </div>
                  <div className="flex items-center gap-1">
                    <HoloSelect
                      value={linkTargetId}
                      options={linkTargetOptions}
                      onChange={setLinkTargetId}
                      size="xs"
                      menuMinWidth={240}
                      className="flex-1 min-w-0 rounded-lg"
                      placeholder="Connect to star..."
                      ariaLabel="Select target star to link"
                    />
                    <HoloSelect
                      value={linkRel}
                      options={linkRelationOptions}
                      onChange={setLinkRel}
                      size="xs"
                      align="right"
                      menuMinWidth={138}
                      className="rounded-lg shrink-0"
                      ariaLabel="Select synapse relationship"
                    />
                    <button
                      type="button"
                      disabled={!linkTargetId}
                      onClick={async () => {
                        if (!linkTargetId) return;
                        try {
                          await api.darwinLinkNodes(selectedNode.id, linkTargetId, linkRel, "User-linked");
                          setLinkTargetId("");
                          await refreshDarwin();
                          pushToast("Synapse forged!", "success");
                        } catch (err) {
                          pushToast(`Link failed: ${String(err)}`, "error");
                        }
                      }}
                      className="h-7 px-2 rounded-lg text-[10.5px] font-semibold cursor-pointer disabled:opacity-40"
                      style={{ backgroundColor: "#34D399", color: "#031518" }}
                    >
                      Link
                    </button>
                  </div>

                  {selectedConnections.length > 0 && (
                    <div className="space-y-1 pt-1">
                      {selectedConnections.map(({ edge, neighbor }) => (
                        <div
                          key={edge.id}
                          onClick={() => {
                            if (neighbor) {
                              setSelectedNodeId(neighbor.id);
                              setFlyToNodeId(neighbor.id);
                            }
                          }}
                          className="px-2 py-1.5 rounded-xl border flex items-center justify-between gap-2 hover:border-cyan-500/40 cursor-pointer"
                          style={{ backgroundColor: "rgba(15,23,42,0.55)", borderColor: "rgba(148,163,184,0.14)" }}
                        >
                          <div className="min-w-0 flex-1">
                            <div className="flex items-center gap-1.5">
                              <span
                                className="w-1.5 h-1.5 rounded-full shrink-0"
                                style={{
                                  backgroundColor:
                                    DARWIN_KIND_COLORS[neighbor?.kind ?? "thought"]?.color ?? "#94A3B8",
                                }}
                              />
                              <span className="text-[11px] font-medium text-slate-100 truncate">
                                {neighbor?.title}
                              </span>
                            </div>
                            <div className="text-[9.5px] font-mono text-slate-400">
                              {edge.relation_type} · {Math.round(edge.weight * 100)}%
                            </div>
                          </div>
                          <button
                            type="button"
                            onClick={async (e) => {
                              e.stopPropagation();
                              try {
                                await api.darwinDeleteEdge(edge.id);
                                await refreshDarwin();
                              } catch (err) {
                                pushToast(`Unlink failed: ${String(err)}`, "error");
                              }
                            }}
                            className="p-1 rounded hover:bg-rose-500/15 text-slate-500 hover:text-rose-400 cursor-pointer shrink-0"
                            title="Remove link"
                          >
                            <Unlink className="w-3 h-3" />
                          </button>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            </motion.div>
          )}
        </AnimatePresence>
      </div>

      {/* LIVING VERTICAL SYNAPSE CONDUIT BRIDGE (Connects 3D Galaxy directly into DARWIN Chat) */}
      <div className="w-[3px] shrink-0 h-full relative vertical-conduit-beam flex items-center justify-center pointer-events-none z-20">
        <span
          className="w-2.5 h-2.5 rounded-full border border-cyan-300/90 shrink-0"
          style={{
            backgroundColor: streaming ? "#22D3EE" : "#0B2938",
            boxShadow: streaming
              ? "0 0 14px rgba(34, 211, 238, 0.95)"
              : "0 0 10px rgba(34, 211, 238, 0.45)",
          }}
        />
      </div>

      {/* RIGHT PANE: ONE UNIFIED, STRAIGHTFORWARD DARWIN CHAT */}
      <aside
        className="w-[468px] max-w-[48vw] shrink-0 h-full flex flex-col overflow-hidden relative"
        style={{
          backgroundColor: "rgba(4, 13, 21, 0.96)",
        }}
      >
        {/* Clean Single-Row Chat Control Bar */}
        <div
          className="h-[44px] px-3 border-b flex items-center justify-between gap-2 shrink-0"
          style={{ borderColor: "rgba(148, 163, 184, 0.14)" }}
        >
          {/* Engine / Model Switcher */}
          <div className="flex items-center gap-1.5 min-w-0 flex-1">
            <HoloSelect
              value={settings.ai_provider}
              options={providerSelectOptions}
              onChange={(val) =>
                void handleProviderChange(val as typeof settings.ai_provider)
              }
              size="sm"
              menuMinWidth={240}
              accentBorder={isCloudProvider || isLocalReady}
              className="max-w-[196px] rounded-lg"
              title="Choose DARWIN's active brain: Local GPU GGUF or Cloud Frontier API"
              ariaLabel="Choose DARWIN AI Engine"
            />

            <button
              type="button"
              onClick={() => setShowModelsModal(true)}
              className="h-7 px-2 rounded-lg border text-[10.5px] font-medium flex items-center gap-1 cursor-pointer hover:bg-white/10 text-cyan-300 shrink-0 transition-colors"
              style={{
                backgroundColor: !isLocalReady && !isCloudProvider ? "rgba(34,211,238,0.12)" : "transparent",
                borderColor:
                  !isLocalReady && !isCloudProvider
                    ? "rgba(34,211,238,0.45)"
                    : "rgba(148,163,184,0.2)",
              }}
              title="Download, load, or unload local GGUF models & GPU inference engines"
            >
              <Download className="w-3 h-3" />
              <span>Models</span>
              <span className="font-mono text-[9.5px] opacity-70">{downloadedModelsCount}</span>
            </button>

            <button
              type="button"
              disabled={voiceBusy || Boolean(voiceStatus?.downloading)}
              onClick={() => void handleToggleVoiceLink()}
              className="h-7 px-2 rounded-lg border text-[10.5px] font-medium flex items-center gap-1 cursor-pointer hover:bg-white/10 shrink-0 transition-all disabled:opacity-60"
              style={{
                color: voiceIsLive
                  ? "#34D399"
                  : voiceIsStandby
                    ? "#67E8F9"
                    : "#94A3B8",
                backgroundColor: voiceIsLive
                  ? "rgba(16,185,129,0.16)"
                  : voiceIsStandby
                    ? "rgba(34,211,238,0.12)"
                    : "transparent",
                borderColor: voiceIsLive
                  ? "rgba(52,211,153,0.55)"
                  : voiceIsStandby
                    ? "rgba(34,211,238,0.4)"
                    : "rgba(148,163,184,0.2)",
              }}
              title={
                !voicePackReady
                  ? "Install 100% CPU DARWIN Voice Pack (~350 MB, 0 MB GPU VRAM)"
                  : voiceIsLive
                    ? "DARWIN Live Voice Link active (click to stop · Ctrl+Shift+V)"
                    : `Start DARWIN Live Voice Link (0 MB GPU VRAM · Ctrl+Shift+V · "${voiceStatus?.config.wake_phrase ?? "Hey Darwin"}")`
              }
            >
              {voiceIsLive ? (
                <Radio className="w-3 h-3 animate-pulse" />
              ) : (
                <Volume2 className="w-3 h-3" />
              )}
              <span>
                {voiceStatus?.downloading
                  ? `${Math.round(voiceStatus.download_percent)}%`
                  : voiceIsLive
                    ? "Live"
                    : voiceIsStandby
                      ? "Standby"
                      : "Voice"}
              </span>
            </button>
          </div>

          {/* Minimalist Utility Icons */}
          <div className="flex items-center gap-0.5 shrink-0">
            <button
              type="button"
              onClick={() => {
                setShowHistoryPopover((v) => !v);
                setShowEvolutionPopover(false);
              }}
              className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer transition-colors"
              style={{ color: showHistoryPopover ? "#34D399" : "#94A3B8" }}
              title={`Chat History (${sessions.length})`}
            >
              <History className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={() => {
                setActiveSessionId(null);
                setMessages([]);
                setActivatedNodeIds([]);
                setActivatedEdgeIds([]);
                setShowHistoryPopover(false);
              }}
              className="p-1.5 rounded-lg hover:bg-white/10 text-slate-400 hover:text-white cursor-pointer transition-colors"
              title="New Chat"
            >
              <Plus className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={() => {
                setShowEvolutionPopover((v) => !v);
                setShowHistoryPopover(false);
              }}
              className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer transition-colors"
              style={{ color: showEvolutionPopover ? "#34D399" : "#94A3B8" }}
              title={`Evolution DNA Log (${evolutionLog.length} generations)`}
            >
              <Dna className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={() => setSettingsOpen(true)}
              className="p-1.5 rounded-lg hover:bg-white/10 text-slate-400 hover:text-white cursor-pointer transition-colors"
              title="Configure API Keys & Hardware Engine"
            >
              <Settings className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        {/* Whisper-Thin Minimalist Hardware Performance Strip (Click to Popover) */}
        <AiTelemetryCockpit
          streaming={streaming}
          livePhase={livePhase}
          isCloudProvider={isCloudProvider}
          providerLabel={isCloudProvider ? `${settings.ai_provider.toUpperCase()} Ready` : undefined}
          onStopStream={() => void api.stopAiStream()}
          onRestartEngine={async () => {
            try {
              const st = await api.restartLocalLlmModel();
              await refreshLocalLlm();
              pushToast(
                `Engine restarted (${st.active_model_name ?? "ready"} · ngl ${st.gpu_layers_used})`,
                "success"
              );
            } catch (e) {
              pushToast(`Restart failed: ${String(e)}`, "error");
            }
          }}
          onBoostVram={async () => {
            try {
              const st = await api.boostLocalLlmVram();
              await refreshLocalLlm();
              pushToast(
                st.gpu_layers_used >= 99
                  ? "Turbo GPU Active — 100% of layers loaded in VRAM!"
                  : `VRAM reclaimed — reloaded at ${st.gpu_layers_used} GPU layers`,
                "success"
              );
            } catch (e) {
              pushToast(`Reclaim failed: ${String(e)}`, "error");
            }
          }}
        />
        {streaming && <div className="darwin-stream-bar shrink-0" />}

        {/* Floating Chat History Popover */}
        <AnimatePresence>
          {showHistoryPopover && (
            <motion.div
              initial={{ opacity: 0, y: -6 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -6 }}
              transition={springs.snappy}
              className="absolute left-3 right-3 top-[78px] z-30 max-h-[300px] rounded-2xl border backdrop-blur-xl shadow-2xl flex flex-col overflow-hidden"
              style={{
                backgroundColor: "rgba(8, 12, 24, 0.97)",
                borderColor: "rgba(52, 211, 153, 0.24)",
              }}
            >
              <div
                className="px-3 py-2 border-b flex items-center justify-between text-[11px] font-semibold text-slate-300"
                style={{ borderColor: "rgba(148,163,184,0.14)" }}
              >
                <span>Saved Conversations ({sessions.length})</span>
                <button
                  type="button"
                  onClick={() => setShowHistoryPopover(false)}
                  className="text-slate-400 hover:text-white cursor-pointer"
                >
                  <X className="w-3.5 h-3.5" />
                </button>
              </div>
              <div className="flex-1 overflow-y-auto p-2 space-y-1">
                {sessions.length === 0 ? (
                  <div className="text-[11px] text-slate-500 text-center py-6">
                    Conversations save automatically.
                  </div>
                ) : (
                  sessions.map((s) => (
                    <div
                      key={s.id}
                      onClick={() => {
                        setActiveSessionId(s.id);
                        setMessages(s.messages);
                        setShowHistoryPopover(false);
                      }}
                      className="group flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-xl border text-[11.5px] cursor-pointer transition-colors hover:bg-white/5"
                      style={{
                        backgroundColor:
                          activeSessionId === s.id ? "rgba(16,185,129,0.14)" : "transparent",
                        borderColor:
                          activeSessionId === s.id
                            ? "rgba(52,211,153,0.35)"
                            : "rgba(148,163,184,0.12)",
                      }}
                    >
                      <span className="truncate text-slate-200">{s.title}</span>
                      <button
                        type="button"
                        onClick={async (e) => {
                          e.stopPropagation();
                          await api.deleteAiSession(s.id);
                          setSessions((prev) => prev.filter((x) => x.id !== s.id));
                          if (activeSessionId === s.id) {
                            setActiveSessionId(null);
                            setMessages([]);
                          }
                        }}
                        className="opacity-0 group-hover:opacity-80 hover:text-rose-400 p-0.5 cursor-pointer shrink-0"
                      >
                        <Trash2 className="w-3 h-3" />
                      </button>
                    </div>
                  ))
                )}
              </div>
            </motion.div>
          )}
        </AnimatePresence>

        {/* Floating Evolution DNA Timeline Popover */}
        <AnimatePresence>
          {showEvolutionPopover && (
            <motion.div
              initial={{ opacity: 0, y: -6 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -6 }}
              transition={springs.snappy}
              className="absolute left-3 right-3 top-[78px] z-30 max-h-[340px] rounded-2xl border backdrop-blur-xl shadow-2xl flex flex-col overflow-hidden"
              style={{
                backgroundColor: "rgba(8, 12, 24, 0.97)",
                borderColor: "rgba(52, 211, 153, 0.24)",
              }}
            >
              <div
                className="px-3 py-2 border-b flex items-center justify-between text-[11px] font-semibold text-slate-300"
                style={{ borderColor: "rgba(148,163,184,0.14)" }}
              >
                <span className="flex items-center gap-1.5">
                  <Dna className="w-3.5 h-3.5 text-emerald-400" />
                  Evolution Timeline (Gen {darwinGraph?.generation ?? 1})
                </span>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    disabled={evolving}
                    onClick={() => void handleEvolve(false)}
                    className="text-[10px] text-cyan-400 hover:underline cursor-pointer"
                  >
                    Fast Pass
                  </button>
                  <button
                    type="button"
                    onClick={() => setShowEvolutionPopover(false)}
                    className="text-slate-400 hover:text-white cursor-pointer"
                  >
                    <X className="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>
              <div className="flex-1 overflow-y-auto p-2.5 space-y-2">
                {evolutionLog.length === 0 ? (
                  <div className="py-8 text-center text-[11px] text-slate-400">
                    Click <strong className="text-emerald-400">Evolve</strong> on the 3D galaxy to record Generation 1.
                  </div>
                ) : (
                  evolutionLog.map((ev) => (
                    <div
                      key={ev.id}
                      className="p-2.5 rounded-xl border space-y-1"
                      style={{ backgroundColor: "rgba(15,23,42,0.65)", borderColor: "rgba(52,211,153,0.2)" }}
                    >
                      <div className="flex items-center justify-between text-[10px] font-mono">
                        <span className="text-emerald-300 font-bold">
                          GEN {ev.generation} · {ev.engine_used}
                        </span>
                        <span className="text-slate-500">
                          {ev.created_at.slice(5, 16).replace("T", " ")}
                        </span>
                      </div>
                      <p className="text-[11px] text-slate-200 leading-relaxed">{ev.summary}</p>
                      <div className="text-[9.5px] font-mono text-slate-400">
                        +{ev.nodes_absorbed} stars · +{ev.synapses_forged} synapses · +{ev.syntheses_born} syntheses
                      </div>
                    </div>
                  ))
                )}
              </div>
            </motion.div>
          )}
        </AnimatePresence>

        {/* SINGLE UNIFIED CONVERSATION STREAM */}
        <div ref={chatScrollRef} className="flex-1 min-h-0 overflow-y-auto px-4 py-4 space-y-3.5">
          {messages.length === 0 && !streaming ? (
            <div className="h-full flex flex-col justify-center items-center text-center px-2 space-y-5">
              <div className="space-y-2">
                <div
                  className="w-11 h-11 rounded-2xl mx-auto flex items-center justify-center"
                  style={{
                    background: "linear-gradient(135deg, rgba(16,185,129,0.2), rgba(6,182,212,0.2))",
                    border: "1px solid rgba(52,211,153,0.38)",
                    color: "#34D399",
                    boxShadow: "0 0 24px rgba(16,185,129,0.18)",
                  }}
                >
                  <Dna className="w-5 h-5" />
                </div>
                <h2 className="text-[15px] font-bold text-slate-100">Ask DARWIN Anything</h2>
                <p className="text-[11.5px] text-slate-400 max-w-[340px] leading-relaxed">
                  One unified chat for your 3D Constellations, tasks, schedules, storyboards, automations, and MCP tools. Relevant stars illuminate live as you talk.
                </p>
              </div>

              {/* 4 Intuitive One-Click Starters */}
              <div className="grid grid-cols-2 gap-2 w-full">
                {QUICK_STARTERS.map((s) => {
                  const Icon =
                    s.icon === "sun"
                      ? Sun
                      : s.icon === "link"
                        ? Link2
                        : s.icon === "zap"
                          ? Zap
                          : Clapperboard;
                  return (
                    <button
                      key={s.id}
                      type="button"
                      onClick={() => void handleSendPrompt(s.prompt)}
                      className="p-2.5 rounded-2xl border text-left hover:bg-white/[0.04] hover:border-emerald-400/35 cursor-pointer transition-all group"
                      style={{
                        backgroundColor: "rgba(15, 23, 42, 0.55)",
                        borderColor: "rgba(148, 163, 184, 0.14)",
                      }}
                    >
                      <Icon className="w-3.5 h-3.5 mb-1.5" style={{ color: s.accent }} />
                      <div className="text-[11.5px] font-semibold text-slate-100">{s.title}</div>
                      <div className="text-[10px] text-slate-400 truncate mt-0.5">{s.subtitle}</div>
                    </button>
                  );
                })}
              </div>

              {!isLocalReady && !isCloudProvider && (
                <button
                  type="button"
                  onClick={() => setShowModelsModal(true)}
                  className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl border text-[11px] font-semibold text-cyan-300 hover:bg-cyan-500/15 cursor-pointer transition-colors"
                  style={{ borderColor: "rgba(34,211,238,0.35)" }}
                >
                  <Download className="w-3.5 h-3.5" />
                  Load a Local Model (or pick a Cloud API above)
                </button>
              )}
            </div>
          ) : (
            <>
              {messages.map((m, idx) => (
                <motion.div
                  key={idx}
                  initial={{ opacity: 0, y: 5 }}
                  animate={{ opacity: 1, y: 0 }}
                  transition={springs.snappy}
                  className={`group flex flex-col ${m.role === "user" ? "items-end" : "items-start"}`}
                >
                  <div
                    className="max-w-[92%] rounded-2xl px-3.5 py-2.5 text-[12.5px] leading-relaxed selectable"
                    style={
                      m.role === "user"
                        ? {
                            background: "linear-gradient(135deg, #059669, #0891B2)",
                            color: "#FFFFFF",
                          }
                        : {
                            backgroundColor: "rgba(15, 23, 42, 0.72)",
                            color: "#F1F5F9",
                            border: "1px solid rgba(148, 163, 184, 0.16)",
                          }
                    }
                  >
                    <MarkdownRenderer content={m.content} inverted={m.role === "user"} />
                  </div>

                  {/* Subtle Save-to-Galaxy & Note Actions on Assistant Replies */}
                  {m.role === "assistant" && (
                    <div className="flex items-center gap-2 mt-1 opacity-0 group-hover:opacity-100 transition-opacity">
                      <button
                        type="button"
                        onClick={async () => {
                          try {
                            const title =
                              m.content
                                .replace(/[#*`]/g, "")
                                .split("\n")
                                .find((l) => l.trim().length > 4)
                                ?.trim()
                                .slice(0, 56) || "DARWIN Synthesis";
                            const star = await api.darwinAbsorbThought({
                              title,
                              content: m.content,
                              kind: "synthesis",
                            });
                            await refreshDarwin();
                            setSelectedNodeId(star.id);
                            setFlyToNodeId(star.id);
                            setActivatedNodeIds([star.id]);
                            pushToast("Saved reply as a glowing 3D Superstar!", "success");
                          } catch (err) {
                            pushToast(`Could not save star: ${String(err)}`, "error");
                          }
                        }}
                        className="inline-flex items-center gap-1 text-[10px] text-emerald-400 hover:underline cursor-pointer"
                      >
                        <Sparkles className="w-2.5 h-2.5" />
                        Save as 3D Star
                      </button>
                      <button
                        type="button"
                        onClick={async () => {
                          try {
                            const title =
                              m.content
                                .replace(/[#*`]/g, "")
                                .split("\n")
                                .find((l) => l.trim().length > 4)
                                ?.trim()
                                .slice(0, 56) || "DARWIN Note";
                            await api.createNote({ title, content_md: m.content });
                            publishFlowThread({
                              label: "Saved DARWIN reply to Scratchpad",
                              actionLabel: "Open Scratchpad",
                              accent: "#34D399",
                              run: () => setSection("notes"),
                            });
                            pushToast("Saved to Scratchpad", "success");
                          } catch (err) {
                            pushToast(`Could not save note: ${String(err)}`, "error");
                          }
                        }}
                        className="inline-flex items-center gap-1 text-[10px] text-slate-400 hover:text-slate-200 cursor-pointer"
                      >
                        <FileText className="w-2.5 h-2.5" />
                        Save Note
                      </button>
                    </div>
                  )}

                  {/* Executed Tools & Rich Interactive Cards */}
                  {m.tool_calls && m.tool_calls.length > 0 && (
                    <div className="mt-1.5 w-full space-y-1.5">
                      <div className="flex flex-wrap items-center gap-1">
                        {m.tool_calls.map((tc, i) => {
                          const jump = toolJumpTarget(tc.tool_name, tc.result);
                          return (
                            <div key={i} className="flex items-center gap-1">
                              <span
                                className="px-2 py-0.5 rounded-lg border font-mono text-[9.5px] flex items-center gap-1"
                                style={{
                                  backgroundColor: "rgba(3, 6, 15, 0.85)",
                                  borderColor: tc.is_error
                                    ? "rgba(244,63,94,0.4)"
                                    : "rgba(52,211,153,0.24)",
                                  color: tc.is_error ? "#FDA4AF" : "#94A3B8",
                                }}
                              >
                                <Wrench className="w-2.5 h-2.5 text-emerald-400" />
                                <span>{tc.tool_name}</span>
                              </span>
                              {jump && !tc.is_error && (
                                <button
                                  type="button"
                                  onClick={() =>
                                    jump.section === "month"
                                      ? openCalendarOnDate(jump.date)
                                      : setSection(jump.section)
                                  }
                                  className="flex items-center gap-0.5 px-1.5 py-0.5 rounded-lg border text-[10px] font-medium cursor-pointer text-cyan-300 hover:bg-cyan-500/15"
                                  style={{ borderColor: "rgba(34,211,238,0.3)" }}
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
                              <div className="mt-1.5">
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
                      className="max-w-[90%] rounded-xl px-3 py-2 text-[10.5px] font-mono text-slate-400 whitespace-pre-wrap border"
                      style={{
                        backgroundColor: "rgba(3, 6, 15, 0.85)",
                        borderColor: "rgba(168, 85, 247, 0.25)",
                      }}
                    >
                      <div className="text-[9.5px] uppercase tracking-wider text-purple-400 mb-0.5">
                        Reasoning...
                      </div>
                      {streamReasoning}
                    </div>
                  )}
                  <div
                    className="max-w-[92%] rounded-2xl px-3.5 py-2.5 border text-[12.5px] space-y-2"
                    style={{
                      backgroundColor: "rgba(15, 23, 42, 0.78)",
                      borderColor: "rgba(52, 211, 153, 0.35)",
                    }}
                  >
                    {streamTools.length > 0 && (
                      <div className="flex flex-wrap items-center gap-1">
                        {streamTools.map((tc, i) => (
                          <span
                            key={i}
                            className="px-2 py-0.5 rounded-lg border font-mono text-[9.5px] flex items-center gap-1 text-emerald-300"
                            style={{
                              backgroundColor: "rgba(16,185,129,0.1)",
                              borderColor: "rgba(16,185,129,0.3)",
                            }}
                          >
                            <Wrench className="w-2.5 h-2.5" />
                            {tc.tool_name}
                          </span>
                        ))}
                      </div>
                    )}
                    {streamText ? (
                      <MarkdownRenderer content={streamText} />
                    ) : (
                      <span className="flex items-center gap-2 text-[11.5px] text-slate-300">
                        <Sparkles className="w-3.5 h-3.5 animate-pulse text-emerald-400" />
                        {livePhase?.detail ||
                          (streamTools.length > 0
                            ? "Synthesizing tool results..."
                            : "Thinking...")}
                      </span>
                    )}
                  </div>
                </div>
              )}
            </>
          )}
        </div>

        {/* CLEAN UNIFIED COMPOSER */}
        <div
          className="p-3 border-t shrink-0 relative"
          style={{ borderColor: "rgba(148, 163, 184, 0.14)", backgroundColor: "rgba(5, 8, 16, 0.96)" }}
        >
          {/* 1-Click Self-Healing Banner whenever DARWIN is pointed at an external :8000 bridge */}
          {isDeadLocalCustomBridge && bestLocalStandaloneModel && (
            <div
              className="mb-2.5 px-3 py-2 rounded-xl border flex items-center justify-between gap-2"
              style={{
                background:
                  "linear-gradient(135deg, rgba(8, 36, 48, 0.92), rgba(5, 20, 32, 0.95))",
                borderColor: "rgba(34, 211, 238, 0.42)",
              }}
            >
              <div className="min-w-0">
                <div className="text-[11px] font-semibold text-cyan-200 truncate">
                  External `:8000` vLLM bridge selected
                </div>
                <div className="text-[10px] text-slate-400 truncate">
                  No external server needed — run {bestLocalStandaloneModel.name}
                  {isDflashInstalled ? " + DFlash" : ""} natively on GPU.
                </div>
              </div>
              <button
                type="button"
                disabled={bootingLocalGpu}
                onClick={() => void switchToLocalGpuAndBoot()}
                className="holo-cta px-2.5 py-1.5 rounded-lg text-[10.5px] font-bold shrink-0 cursor-pointer disabled:opacity-50"
              >
                {bootingLocalGpu
                  ? "Booting GPU..."
                  : `Use Local GPU${isDflashInstalled ? " + DFlash" : ""}`}
              </button>
            </div>
          )}

          {/* Floating @Context Picker Popover */}
          <AnimatePresence>
            {showContextMenu && (
              <motion.div
                initial={{ opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: 6 }}
                transition={springs.snappy}
                className="absolute left-3 right-3 bottom-[calc(100%+6px)] z-30 p-2.5 rounded-2xl border backdrop-blur-xl shadow-2xl space-y-2"
                style={{
                  backgroundColor: "rgba(8, 12, 24, 0.97)",
                  borderColor: "rgba(52, 211, 153, 0.28)",
                }}
              >
                <div className="flex items-center justify-between text-[10px] font-mono uppercase tracking-wider text-slate-400">
                  <span>Pin Live Workspace Context</span>
                  <button
                    type="button"
                    onClick={() => setShowContextMenu(false)}
                    className="text-slate-400 hover:text-white cursor-pointer"
                  >
                    <X className="w-3 h-3" />
                  </button>
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {CONTEXT_PIN_CHIPS.map((chip) => {
                    const active = pinnedContextTokens.includes(chip.token);
                    return (
                      <button
                        key={chip.token}
                        type="button"
                        onClick={() =>
                          setPinnedContextTokens((prev) =>
                            prev.includes(chip.token)
                              ? prev.filter((x) => x !== chip.token)
                              : [...prev, chip.token]
                          )
                        }
                        className="px-2 py-1 rounded-lg border font-mono text-[10.5px] cursor-pointer transition-colors"
                        style={{
                          backgroundColor: active ? "rgba(16,185,129,0.18)" : "rgba(15,23,42,0.7)",
                          borderColor: active ? "rgba(52,211,153,0.45)" : "rgba(148,163,184,0.18)",
                          color: active ? "#34D399" : "#CBD5E1",
                        }}
                      >
                        {active ? "✓ " : "+ "}
                        {chip.token}
                      </button>
                    );
                  })}
                </div>
              </motion.div>
            )}
          </AnimatePresence>

          <form
            onSubmit={(e) => {
              e.preventDefault();
              void handleSendPrompt();
            }}
            className="rounded-2xl border overflow-hidden transition-colors focus-within:border-emerald-400/45"
            style={{
              backgroundColor: "rgba(10, 15, 30, 0.9)",
              borderColor: "rgba(148, 163, 184, 0.2)",
            }}
          >
            {/* Active Pinned Context Badges (only visible when pinned!) */}
            {pinnedContextTokens.length > 0 && (
              <div className="px-3 pt-2 flex flex-wrap gap-1">
                {pinnedContextTokens.map((tok) => (
                  <span
                    key={tok}
                    className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-md font-mono text-[9.5px] bg-emerald-500/15 text-emerald-300 border border-emerald-500/30"
                  >
                    {tok}
                    <button
                      type="button"
                      onClick={() =>
                        setPinnedContextTokens((prev) => prev.filter((x) => x !== tok))
                      }
                      className="hover:text-white cursor-pointer"
                    >
                      <X className="w-2.5 h-2.5" />
                    </button>
                  </span>
                ))}
              </div>
            )}

            <AutoGrowTextarea
              minRows={1}
              maxHeight={150}
              submitOnEnter
              value={input}
              onChange={(e) => setInput(e.target.value)}
              onEnterSubmit={() => {
                if (!streaming && input.trim()) void handleSendPrompt();
              }}
              placeholder={
                isCloudProvider
                  ? `Message DARWIN (${settings.ai_model})...`
                  : isLocalReady
                    ? `Message DARWIN (${localLlmStatus?.active_model_name})...`
                    : "Message DARWIN — load a model or pick a Cloud API above..."
              }
              className="w-full px-3.5 pt-2.5 pb-1.5 bg-transparent text-[12.5px] text-slate-100 outline-none placeholder:text-slate-500"
            />

            {/* Minimalist Composer Utility Footer */}
            <div className="px-2.5 pb-2 pt-1 flex items-center justify-between gap-2">
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  onClick={() => setShowContextMenu((v) => !v)}
                  className="h-6 px-2 rounded-lg text-[10.5px] font-medium flex items-center gap-1 cursor-pointer hover:bg-white/10 transition-colors"
                  style={{
                    color:
                      pinnedContextTokens.length > 0 || showContextMenu ? "#34D399" : "#94A3B8",
                    backgroundColor: showContextMenu ? "rgba(16,185,129,0.14)" : "transparent",
                  }}
                  title="Pin live workspace context (@Today, @Storyboard, @Goals, etc.)"
                >
                  <AtSign className="w-3 h-3" />
                  <span>Context</span>
                  {pinnedContextTokens.length > 0 && (
                    <span className="font-mono text-[9.5px]">({pinnedContextTokens.length})</span>
                  )}
                </button>

                <button
                  type="button"
                  onClick={async () => {
                    const next = !fastMode;
                    setFastMode(next);
                    await api.updateLocalLlmConfig({ fast_mode: next }).catch(() => {});
                  }}
                  className="h-6 px-2 rounded-lg text-[10.5px] font-medium flex items-center gap-1 cursor-pointer hover:bg-white/10 transition-colors"
                  style={{
                    color: fastMode ? "#34D399" : "#C084FC",
                  }}
                  title={
                    fastMode
                      ? "Instant Mode: fast direct answers (click for Deep Think)"
                      : "Deep Think Mode: extended reasoning (click for Instant)"
                  }
                >
                  {fastMode ? <Zap className="w-3 h-3" /> : <Brain className="w-3 h-3" />}
                  <span>{fastMode ? "Fast" : "Deep"}</span>
                </button>

                <button
                  type="button"
                  onClick={() => setEnableMcp((v) => !v)}
                  className="h-6 px-2 rounded-lg text-[10.5px] font-mono flex items-center gap-1 cursor-pointer hover:bg-white/10 transition-colors"
                  style={{ color: enableMcp ? "#67E8F9" : "#64748B" }}
                  title="Toggle connected external MCP tools in this conversation"
                >
                  <Cpu className="w-3 h-3" />
                  <span>MCP{mcpTools.length > 0 ? `·${mcpTools.length}` : ""}</span>
                </button>
              </div>

              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  disabled={voiceBusy || Boolean(voiceStatus?.downloading)}
                  onClick={() => void handleQuickDictate()}
                  className="h-7 w-7 rounded-xl border flex items-center justify-center cursor-pointer transition-all hover:bg-white/10 disabled:opacity-45"
                  style={{
                    color: voiceIsDictation ? "#22D3EE" : "#94A3B8",
                    backgroundColor: voiceIsDictation ? "rgba(34,211,238,0.16)" : "transparent",
                    borderColor: voiceIsDictation
                      ? "rgba(34,211,238,0.55)"
                      : "rgba(148,163,184,0.2)",
                  }}
                  title={
                    voiceIsDictation
                      ? "Listening for dictation — click to stop"
                      : "Quick Dictation: speak into the text box (silent Text Command mode)"
                  }
                >
                  <Mic className={`w-3.5 h-3.5 ${voiceIsDictation ? "animate-pulse" : ""}`} />
                </button>

                {streaming ? (
                  <button
                    type="button"
                    onClick={() => void api.stopAiStream()}
                    className="h-7 px-3 rounded-xl bg-rose-500 text-white text-[11px] font-semibold flex items-center gap-1 cursor-pointer hover:brightness-110"
                  >
                    <Square className="w-3 h-3" />
                    Stop
                  </button>
                ) : (
                  <button
                    type="submit"
                    disabled={!input.trim()}
                    className="holo-cta h-7 px-3 rounded-xl text-[11px] font-bold flex items-center gap-1 cursor-pointer disabled:opacity-35"
                  >
                    <Send className="w-3 h-3" />
                    Send
                  </button>
                )}
              </div>
            </div>
          </form>
        </div>
      </aside>

      {/* SLEEK SLIDE-OVER MODELS & DOWNLOADS MODAL (ZERO EXTRA TAB!) */}
      <AnimatePresence>
        {showModelsModal && (
          <motion.div
            key="darwin-models-backdrop"
            variants={backdropVariants}
            initial="initial"
            animate="animate"
            exit="exit"
            className="fixed inset-0 z-50 flex items-center justify-center p-4"
            style={{ backgroundColor: "rgba(2, 5, 12, 0.72)", backdropFilter: "blur(10px)" }}
            onClick={() => setShowModelsModal(false)}
          >
            <motion.div
              key="darwin-models-dialog"
              variants={modalVariants}
              initial="initial"
              animate="animate"
              exit="exit"
              onClick={(e) => e.stopPropagation()}
              className="w-full max-w-4xl h-[84vh] rounded-3xl border flex flex-col overflow-hidden"
              style={{
                backgroundColor: "var(--bg-elevated)",
                borderColor: "rgba(52, 211, 153, 0.3)",
                boxShadow: "0 24px 64px rgba(0, 0, 0, 0.75)",
              }}
            >
              <div
                className="px-5 py-3.5 border-b flex items-center justify-between gap-3 shrink-0"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                <div className="flex items-center gap-2.5">
                  <div
                    className="w-8 h-8 rounded-xl flex items-center justify-center"
                    style={{
                      background: "linear-gradient(135deg, rgba(16,185,129,0.2), rgba(6,182,212,0.2))",
                      border: "1px solid rgba(52,211,153,0.4)",
                      color: "#34D399",
                    }}
                  >
                    <Download className="w-4 h-4" />
                  </div>
                  <div>
                    <h2 className="text-sm font-bold">DARWIN Models &amp; Local Engine Hub</h2>
                    <p className="text-[11px] opacity-65">
                      Download curated GGUFs or any HuggingFace model, install GPU backends, or switch to Cloud APIs in Settings.
                    </p>
                  </div>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => {
                      setShowModelsModal(false);
                      setSettingsOpen(true);
                    }}
                    className="px-2.5 py-1.5 rounded-xl border text-[11px] font-medium cursor-pointer hover:bg-white/10 flex items-center gap-1.5"
                    style={{ borderColor: "var(--border-subtle)" }}
                  >
                    <Settings className="w-3.5 h-3.5" />
                    Cloud API Keys
                  </button>
                  <button
                    type="button"
                    onClick={() => setShowModelsModal(false)}
                    className="p-1.5 rounded-xl hover:bg-white/10 opacity-70 hover:opacity-100 cursor-pointer"
                  >
                    <X className="w-4 h-4" />
                  </button>
                </div>
              </div>
              <div className="flex-1 min-h-0 overflow-hidden">
                <Suspense
                  fallback={
                    <div className="h-full flex items-center justify-center">
                      <div
                        className="w-5 h-5 rounded-full border-2 border-t-transparent animate-spin"
                        style={{ borderColor: "#10B981", borderTopColor: "transparent" }}
                      />
                    </div>
                  }
                >
                  <LocalLlmView
                    modelsOnly
                    onModelLoaded={() => setShowModelsModal(false)}
                  />
                </Suspense>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
};
