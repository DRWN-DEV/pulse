import React, {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { api } from "../lib/tauri";
import type {
  AiChatMessage,
  AiChatSession,
  AiToolCallTrace,
  DarwinEdge,
  DarwinNode,
  LlmEnginePhaseEvent,
  LlmStreamChunkEvent,
  LlmStreamDoneEvent,
  VoiceAmplitudeEvent,
  VoiceStatus,
  VoiceTranscriptEvent,
} from "../types";
import { usePulse } from "./PulseContext";

export function resonateConstellationForText(
  text: string,
  nodes: DarwinNode[],
  edges: DarwinEdge[]
): { nodeIds: string[]; edgeIds: string[]; topNodeId: string | null } {
  const tokens = text
    .toLowerCase()
    .replace(/[^a-z0-9\s]/g, " ")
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

interface DarwinChatContextValue {
  sessions: AiChatSession[];
  activeSessionId: string | null;
  messages: AiChatMessage[];
  input: string;
  setInput: React.Dispatch<React.SetStateAction<string>>;
  pinnedContextTokens: string[];
  setPinnedContextTokens: React.Dispatch<React.SetStateAction<string[]>>;
  fastMode: boolean;
  setFastMode: React.Dispatch<React.SetStateAction<boolean>>;
  enableMcp: boolean;
  setEnableMcp: React.Dispatch<React.SetStateAction<boolean>>;
  streaming: boolean;
  streamText: string;
  streamReasoning: string;
  streamTools: AiToolCallTrace[];
  livePhase: LlmEnginePhaseEvent | null;
  liveTps: number;
  unreadBackgroundReply: string | null;
  clearUnreadBackgroundReply: () => void;
  activatedNodeIds: string[];
  activatedEdgeIds: string[];
  flyToNodeId: string | null;
  setActivatedNodeIds: React.Dispatch<React.SetStateAction<string[]>>;
  setActivatedEdgeIds: React.Dispatch<React.SetStateAction<string[]>>;
  setFlyToNodeId: React.Dispatch<React.SetStateAction<string | null>>;
  voiceStatus: VoiceStatus | null;
  setVoiceStatus: React.Dispatch<React.SetStateAction<VoiceStatus | null>>;
  voiceBusy: boolean;
  voiceVisualRef: React.MutableRefObject<{ state: string; level: number }>;
  sendPrompt: (overrideText?: string, sendOpts?: { voiceMode?: boolean }) => Promise<void>;
  stopStream: () => Promise<void>;
  loadSession: (session: AiChatSession) => void;
  deleteSession: (id: string) => Promise<void>;
  startNewChat: () => void;
  refreshSessions: () => Promise<void>;
  toggleVoiceLink: () => Promise<void>;
  quickDictate: () => Promise<void>;
}

const DarwinChatContext = createContext<DarwinChatContextValue | null>(null);

export const DarwinChatProvider: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const {
    section,
    setSection,
    darwinGraph,
    refreshDarwin,
    refreshLocalLlm,
    refreshProductivity,
    refreshStudio,
    localLlmStatus,
    localLlmModels,
    pendingAiPrompt,
    clearPendingAiPrompt,
    settings,
    pushToast,
  } = usePulse();

  const [sessions, setSessions] = useState<AiChatSession[]>([]);
  const [activeSessionId, setActiveSessionId] = useState<string | null>(null);
  const [messages, setMessages] = useState<AiChatMessage[]>([]);
  const [input, setInput] = useState("");
  const [pinnedContextTokens, setPinnedContextTokens] = useState<string[]>([]);
  const [fastMode, setFastMode] = useState(true);
  const [enableMcp, setEnableMcp] = useState(true);

  const [streaming, setStreaming] = useState(false);
  const [streamText, setStreamText] = useState("");
  const [streamReasoning, setStreamReasoning] = useState("");
  const [streamTools, setStreamTools] = useState<AiToolCallTrace[]>([]);
  const [livePhase, setLivePhase] = useState<LlmEnginePhaseEvent | null>(null);
  const [liveTps, setLiveTps] = useState(0);
  const [unreadBackgroundReply, setUnreadBackgroundReply] = useState<string | null>(null);

  const [activatedNodeIds, setActivatedNodeIds] = useState<string[]>([]);
  const [activatedEdgeIds, setActivatedEdgeIds] = useState<string[]>([]);
  const [flyToNodeId, setFlyToNodeId] = useState<string | null>(null);

  const [voiceStatus, setVoiceStatus] = useState<VoiceStatus | null>(null);
  const [voiceBusy, setVoiceBusy] = useState(false);

  const voiceVisualRef = useRef<{ state: string; level: number }>({ state: "idle", level: 0 });
  const voiceStatusRef = useRef<VoiceStatus | null>(null);
  voiceStatusRef.current = voiceStatus;

  const messagesRef = useRef(messages);
  messagesRef.current = messages;
  const activeSessionIdRef = useRef(activeSessionId);
  activeSessionIdRef.current = activeSessionId;
  const sectionRef = useRef(section);
  sectionRef.current = section;
  const nodesRef = useRef<DarwinNode[]>(darwinGraph?.nodes ?? []);
  nodesRef.current = darwinGraph?.nodes ?? [];
  const edgesRef = useRef<DarwinEdge[]>(darwinGraph?.edges ?? []);
  edgesRef.current = darwinGraph?.edges ?? [];
  const activeReqIdRef = useRef<string | null>(null);
  const streamTextBufRef = useRef("");
  const streamReasoningBufRef = useRef("");
  const streamTpsRef = useRef(0);
  const streamFlushRafRef = useRef<number | null>(null);
  const hydratedSessionsRef = useRef(false);
  const unreadTimerRef = useRef<number | null>(null);

  const clearUnreadBackgroundReply = useCallback(() => {
    if (unreadTimerRef.current !== null) {
      window.clearTimeout(unreadTimerRef.current);
      unreadTimerRef.current = null;
    }
    setUnreadBackgroundReply(null);
  }, []);

  // Clear unread background badge as soon as user returns to DARWIN
  useEffect(() => {
    if (section === "darwin" || section === "local_ai") {
      clearUnreadBackgroundReply();
    }
  }, [section, clearUnreadBackgroundReply]);

  useEffect(() => {
    if (localLlmStatus?.config) {
      setFastMode(localLlmStatus.config.fast_mode);
    }
  }, [localLlmStatus?.config?.fast_mode]);

  const refreshSessions = useCallback(async () => {
    try {
      const all = await api.listAiSessions();
      setSessions(all);
      // On very first boot, auto-restore the most recent conversation so chat persists even across app restarts!
      if (!hydratedSessionsRef.current) {
        hydratedSessionsRef.current = true;
        if (all.length > 0 && messagesRef.current.length === 0) {
          setActiveSessionId(all[0].id);
          setMessages(all[0].messages);
        }
      }
    } catch {
      // ignore non-critical
    }
  }, []);

  useEffect(() => {
    void refreshSessions();
    void api
      .voiceGetStatus()
      .then((st) => {
        setVoiceStatus(st);
        voiceVisualRef.current.state = st.state;
      })
      .catch(() => {});
  }, [refreshSessions]);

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

  const clearStreamBuffers = useCallback(() => {
    if (streamFlushRafRef.current !== null) {
      window.cancelAnimationFrame(streamFlushRafRef.current);
      streamFlushRafRef.current = null;
    }
    streamTextBufRef.current = "";
    streamReasoningBufRef.current = "";
    streamTpsRef.current = 0;
    setStreamText("");
    setStreamReasoning("");
    setLiveTps(0);
  }, []);

  const scheduleStreamFlush = useCallback(() => {
    if (streamFlushRafRef.current !== null) return;
    streamFlushRafRef.current = window.requestAnimationFrame(() => {
      streamFlushRafRef.current = null;
      setStreamText(streamTextBufRef.current);
      setStreamReasoning(streamReasoningBufRef.current);
      if (streamTpsRef.current > 0) setLiveTps(streamTpsRef.current);
    });
  }, []);

  const isLocalReady = localLlmStatus?.state === "ready";
  const bestLocalStandaloneModel = useMemo(() => {
    const standalone = localLlmModels.filter((m) => {
      if (!m.downloaded) return false;
      const hay = `${m.id} ${m.name} ${m.file_name}`.toLowerCase();
      return !hay.includes("dflash") && !hay.includes("mmproj") && !hay.includes("draft");
    });
    return (
      standalone.find((m) => m.id === "ornith-1.5-9b-turbo") ??
      standalone.find((m) => m.id === "ornith-1.5-9b") ??
      standalone[0] ??
      null
    );
  }, [localLlmModels]);

  const isDflashInstalled = useMemo(
    () =>
      localLlmModels.some(
        (m) => m.downloaded && `${m.id} ${m.file_name}`.toLowerCase().includes("dflash")
      ),
    [localLlmModels]
  );

  const markUnreadIfAway = useCallback(
    (replyContent: string) => {
      if (sectionRef.current === "darwin" || sectionRef.current === "local_ai") return;
      const clean = replyContent
        .replace(/<think>[\s\S]*?<\/think>/gi, "")
        .replace(/[*_`#>]/g, "")
        .replace(/\s+/g, " ")
        .trim();
      if (!clean) return;
      setUnreadBackgroundReply(clean.slice(0, 96));
      if (unreadTimerRef.current !== null) {
        window.clearTimeout(unreadTimerRef.current);
      }
      unreadTimerRef.current = window.setTimeout(() => {
        setUnreadBackgroundReply(null);
        unreadTimerRef.current = null;
      }, 9000);
    },
    []
  );

  const sendPrompt = useCallback(
    async (overrideText?: string, sendOpts?: { voiceMode?: boolean }) => {
      const raw = (overrideText ?? input).trim();
      if (!raw || streamingRef.current) return;

      const isVoiceTurn = Boolean(sendOpts?.voiceMode || voiceStatusRef.current?.mode === "live");
      const missingPins = pinnedContextTokens.filter(
        (tok) => !raw.toLowerCase().includes(tok.toLowerCase())
      );
      const content =
        missingPins.length > 0 && !overrideText ? `${missingPins.join(" ")} ${raw}` : raw;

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
      if (!overrideText) setInput("");
      streamingRef.current = true;
      setStreaming(true);
      clearUnreadBackgroundReply();
      clearStreamBuffers();
      setStreamTools([]);
      setLivePhase({
        request_id: reqId,
        phase: "assembling_context",
        detail: "Assembling live Pulse & DARWIN context...",
        round: 1,
        max_rounds: 6,
      });
      // Safety watchdog: never allow the chat UI to lock up in `streaming=true` permanently if IPC drops
      const stuckGuardTimer = window.setTimeout(() => {
        if (activeReqIdRef.current === reqId) {
          activeReqIdRef.current = null;
          streamingRef.current = false;
          setStreaming(false);
          setLivePhase(null);
          pushToast("DARWIN turn timed out — ready for your next prompt.", "warning");
        }
      }, 95_000);

      try {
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
          streamingRef.current = false;
          setStreaming(false);
          clearStreamBuffers();
          setStreamTools([]);
          setLivePhase(null);
          const finalList = [...messagesRef.current, resolvedMsg];
          setMessages(finalList);
          markUnreadIfAway(resolvedMsg.content);
          void persistSession(finalList, activeSessionIdRef.current);
          void refreshProductivity();
          void refreshStudio();
          void refreshDarwin();
        }
      } catch (err) {
        if (activeReqIdRef.current === reqId) {
          activeReqIdRef.current = null;
          streamingRef.current = false;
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
      } finally {
        window.clearTimeout(stuckGuardTimer);
      }
    },
    [
      bestLocalStandaloneModel,
      clearStreamBuffers,
      clearUnreadBackgroundReply,
      enableMcp,
      fastMode,
      input,
      isDflashInstalled,
      isLocalReady,
      markUnreadIfAway,
      persistSession,
      pinnedContextTokens,
      pushToast,
      refreshDarwin,
      refreshLocalLlm,
      refreshProductivity,
      refreshStudio,
      settings.ai_model,
      settings.ai_provider,
    ]
  );

  const sendPromptRef = useRef(sendPrompt);
  sendPromptRef.current = sendPrompt;
  const streamingRef = useRef(streaming);
  streamingRef.current = streaming;
  const queuedVoicePromptRef = useRef<string | null>(null);

  // Dispatch any spoken voice prompt queued while an earlier reply was finishing
  useEffect(() => {
    if (streaming) return;
    const queued = queuedVoicePromptRef.current;
    if (!queued) return;
    queuedVoicePromptRef.current = null;
    void sendPrompt(queued, { voiceMode: true });
  }, [streaming, sendPrompt]);

  // Consume prompts launched from Command Palette, Trends Radar, Storyboard, Browser, or Task Drawer
  useEffect(() => {
    if (!pendingAiPrompt || streaming) return;
    const text = pendingAiPrompt;
    clearPendingAiPrompt();
    void sendPrompt(text);
  }, [pendingAiPrompt, streaming, clearPendingAiPrompt, sendPrompt]);

  // SINGLE ROOT STREAMING & VOICE EVENT ENGINE (Never unmounts on tab switches!)
  useEffect(() => {
    const unsubs = [
      api.onEvent<LlmStreamChunkEvent>("pulse://llm-stream-chunk", (ev) => {
        if (ev.request_id !== activeReqIdRef.current) return;
        if (ev.delta) streamTextBufRef.current += ev.delta;
        if (ev.reasoning_delta) streamReasoningBufRef.current += ev.reasoning_delta;
        if (ev.tok_per_sec && ev.tok_per_sec > 0) streamTpsRef.current = ev.tok_per_sec;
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
      api.onEvent<{ request_id: string; trace: AiToolCallTrace }>("pulse://llm-stream-tool", (ev) => {
        if (ev.request_id !== activeReqIdRef.current) return;
        setStreamTools((prev) => [...prev, ev.trace]);
        if (streamFlushRafRef.current !== null) {
          window.cancelAnimationFrame(streamFlushRafRef.current);
          streamFlushRafRef.current = null;
        }
        streamTextBufRef.current = "";
        setStreamText("");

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
      }),
      api.onEvent<LlmStreamDoneEvent>("pulse://llm-stream-done", (ev) => {
        if (ev.request_id !== activeReqIdRef.current) return;
        activeReqIdRef.current = null;
        streamingRef.current = false;
        setStreaming(false);
        clearStreamBuffers();
        setStreamTools([]);
        setLivePhase(null);
        const finalList = [...messagesRef.current, ev.message];
        setMessages(finalList);
        markUnreadIfAway(ev.message.content);
        void persistSession(finalList, activeSessionIdRef.current);
        void refreshProductivity();
        void refreshStudio();
        void refreshDarwin();
      }),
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
          if (streamingRef.current) {
            queuedVoicePromptRef.current = spoken;
          } else {
            void sendPromptRef.current(spoken, { voiceMode: true });
          }
        } else {
          setInput((prev) => (prev.trim() ? `${prev.trim()} ${spoken}` : spoken));
        }
      }),
      api.onEvent<{ phase?: string }>("pulse://voice-barge-in", () => {
        voiceVisualRef.current = { state: "listening", level: 0.72 };
        queuedVoicePromptRef.current = null;
        if (streamingRef.current || activeReqIdRef.current) {
          const partial = streamTextBufRef.current.trim();
          activeReqIdRef.current = null;
          streamingRef.current = false;
          setStreaming(false);
          clearStreamBuffers();
          setStreamTools([]);
          setLivePhase(null);
          if (partial) {
            const clipped = partial.endsWith("—") ? partial : `${partial} —`;
            const nextList: AiChatMessage[] = [
              ...messagesRef.current,
              {
                role: "assistant",
                content: clipped,
                timestamp: new Date().toISOString(),
              },
            ];
            setMessages(nextList);
            void persistSession(nextList, activeSessionIdRef.current);
          }
        }
      }),
      api.onEvent<{ keyword?: string }>("pulse://voice-wake", () => {
        voiceVisualRef.current = { state: "listening", level: 0.85 };
      }),
      api.onEvent<{ action: string; mode?: string }>("pulse://voice-hotkey", (ev) => {
        if (ev.action === "needs_install") {
          setSection("darwin");
          pushToast(
            "Install DARWIN's 100% CPU Voice Pack (~350 MB) from the Voice button in DARWIN or Settings.",
            "info"
          );
        } else if (ev.action === "toggled" && ev.mode === "live") {
          pushToast("DARWIN Voice Link active (0 MB GPU VRAM) — listening...", "info");
        }
      }),
    ];
    return () => {
      if (streamFlushRafRef.current !== null) {
        window.cancelAnimationFrame(streamFlushRafRef.current);
        streamFlushRafRef.current = null;
      }
      unsubs.forEach((p) => p.then((fn) => fn()).catch(() => {}));
    };
  }, [
    clearStreamBuffers,
    markUnreadIfAway,
    persistSession,
    pushToast,
    refreshDarwin,
    refreshProductivity,
    refreshStudio,
    scheduleStreamFlush,
    setSection,
  ]);

  const stopStream = useCallback(async () => {
    activeReqIdRef.current = null;
    streamingRef.current = false;
    setStreaming(false);
    setLivePhase(null);
    await api.stopAiStream().catch(() => {});
  }, []);

  const loadSession = useCallback((session: AiChatSession) => {
    setActiveSessionId(session.id);
    setMessages(session.messages);
  }, []);

  const deleteSession = useCallback(
    async (id: string) => {
      await api.deleteAiSession(id);
      setSessions((prev) => prev.filter((x) => x.id !== id));
      if (activeSessionIdRef.current === id) {
        setActiveSessionId(null);
        setMessages([]);
      }
    },
    []
  );

  const startNewChat = useCallback(() => {
    setActiveSessionId(null);
    setMessages([]);
    setActivatedNodeIds([]);
    setActivatedEdgeIds([]);
  }, []);

  const toggleVoiceLink = useCallback(async () => {
    if (voiceBusy) return;
    setVoiceBusy(true);
    try {
      const current = voiceStatusRef.current ?? (await api.voiceGetStatus());
      if (!current.pack_installed || !current.whisper_installed) {
        pushToast("Installing DARWIN Pocket TTS Voice Pack (~265 MB, 0 MB GPU VRAM)...", "info");
        const installed = await api.voiceInstallPack();
        setVoiceStatus(installed);
        pushToast("DARWIN Pocket TTS Voice Pack ready! Activating Live Voice Link...", "success");
        const live = await api.voiceSetMode("live");
        setVoiceStatus(live);
        return;
      }
      const nextMode = current.mode === "live" ? "off" : "live";
      const updated = await api.voiceSetMode(nextMode);
      setVoiceStatus(updated);
      if (nextMode === "live") {
        const customMatch = updated.custom_voices?.find(
          (v) => `custom:${v.id}` === updated.config.voice_id
        );
        const voiceLabel = customMatch
          ? customMatch.name
          : updated.config.voice_id === "jarvis_authentic"
            ? "J.A.R.V.I.S. Authentic"
            : updated.config.voice_id === "jarvis_wry"
              ? "J.A.R.V.I.S. Wry Wit"
              : updated.config.voice_id === "jarvis_tactical"
                ? "J.A.R.V.I.S. Tactical"
                : updated.config.voice_id === "pocket_butler"
                  ? "DARWIN Butler (Pocket TTS)"
                  : updated.config.voice_id === "bm_george"
                    ? "George"
                    : updated.config.voice_id;
        pushToast(
          `Voice Link live (${voiceLabel} · 0 MB VRAM) — speak anytime or say "${updated.config.wake_phrase}"`,
          "success"
        );
      }
    } catch (err) {
      pushToast(`Voice Link error: ${String(err)}`, "error");
    } finally {
      setVoiceBusy(false);
    }
  }, [pushToast, voiceBusy]);

  const quickDictate = useCallback(async () => {
    if (voiceBusy) return;
    setVoiceBusy(true);
    try {
      const current = voiceStatusRef.current ?? (await api.voiceGetStatus());
      if (!current.pack_installed || !current.whisper_installed) {
        pushToast("Installing DARWIN Pocket TTS Voice Pack (~265 MB, 0 MB GPU VRAM)...", "info");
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

  const value = useMemo<DarwinChatContextValue>(
    () => ({
      sessions,
      activeSessionId,
      messages,
      input,
      setInput,
      pinnedContextTokens,
      setPinnedContextTokens,
      fastMode,
      setFastMode,
      enableMcp,
      setEnableMcp,
      streaming,
      streamText,
      streamReasoning,
      streamTools,
      livePhase,
      liveTps,
      unreadBackgroundReply,
      clearUnreadBackgroundReply,
      activatedNodeIds,
      activatedEdgeIds,
      flyToNodeId,
      setActivatedNodeIds,
      setActivatedEdgeIds,
      setFlyToNodeId,
      voiceStatus,
      setVoiceStatus,
      voiceBusy,
      voiceVisualRef,
      sendPrompt,
      stopStream,
      loadSession,
      deleteSession,
      startNewChat,
      refreshSessions,
      toggleVoiceLink,
      quickDictate,
    }),
    [
      sessions,
      activeSessionId,
      messages,
      input,
      pinnedContextTokens,
      fastMode,
      enableMcp,
      streaming,
      streamText,
      streamReasoning,
      streamTools,
      livePhase,
      liveTps,
      unreadBackgroundReply,
      clearUnreadBackgroundReply,
      activatedNodeIds,
      activatedEdgeIds,
      flyToNodeId,
      voiceStatus,
      voiceBusy,
      sendPrompt,
      stopStream,
      loadSession,
      deleteSession,
      startNewChat,
      refreshSessions,
      toggleVoiceLink,
      quickDictate,
    ]
  );

  return <DarwinChatContext.Provider value={value}>{children}</DarwinChatContext.Provider>;
};

export function useDarwinChat(): DarwinChatContextValue {
  const ctx = useContext(DarwinChatContext);
  if (!ctx) throw new Error("useDarwinChat must be used within DarwinChatProvider");
  return ctx;
}
