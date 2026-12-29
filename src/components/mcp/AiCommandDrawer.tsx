import React, { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { Bot, Brain, Cpu, Send, Settings, Sparkles, Square, Wrench, X, Zap } from "lucide-react";
import { backdropVariants, drawerVariants, springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type {
  AiChatMessage,
  AiToolCallTrace,
  LlmStreamChunkEvent,
  LlmStreamDoneEvent,
} from "../../types";
import {
  AiActionCard,
  extractActionCard,
  extractMcpUiResource,
} from "../common/AiActionCard";
import { AutoGrowTextarea } from "../common/AutoGrowTextarea";
import { MarkdownRenderer } from "../common/MarkdownRenderer";
import { SandboxedWidgetFrame } from "../common/SandboxedWidgetFrame";

const QUICK_PROMPTS = [
  "What do I have to do today?",
  "/plan",
  "/overdue",
  "/stats",
];

export const AiCommandDrawer: React.FC = () => {
  const {
    aiDrawerOpen,
    setAiDrawerOpen,
    setSettingsOpen,
    setSection,
    settings,
    localLlmStatus,
    mcpServers,
    mcpTools,
    refreshProductivity,
  } = usePulse();

  const [messages, setMessages] = useState<AiChatMessage[]>([
    {
      role: "assistant",
      content:
        "Pulse AI Command ready. I can read your live tasks, plan your day, run native Pulse tools, and orchestrate connected MCP servers.\n\nAsk **\"What do I have to do today?\"**, try `/plan`, `/stats`, `/add Ship reel tomorrow 5pm !high`, or load **Ornith-1.5 9B / Qwen 3.5 9B** in **Local AI**.",
      timestamp: new Date().toISOString(),
    },
  ]);
  const [input, setInput] = useState("");
  const [enableMcp, setEnableMcp] = useState(true);
  const [fastMode, setFastMode] = useState(true);
  const [sending, setSending] = useState(false);
  const [streamText, setStreamText] = useState("");
  const [streamTools, setStreamTools] = useState<AiToolCallTrace[]>([]);
  const [streamStats, setStreamStats] = useState<{ tok_per_sec: number; ttft_ms: number } | null>(
    null
  );
  const activeReqRef = useRef<string | null>(null);
  const scrollRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const unsubs = [
      api.onEvent<LlmStreamChunkEvent>("pulse://llm-stream-chunk", (ev) => {
        if (ev.request_id !== activeReqRef.current) return;
        if (ev.delta) setStreamText((prev) => prev + ev.delta);
        setStreamStats({ tok_per_sec: ev.tok_per_sec, ttft_ms: ev.ttft_ms });
        scrollRef.current?.scrollTo({ top: scrollRef.current.scrollHeight, behavior: "auto" });
      }),
      api.onEvent<{ request_id: string }>("pulse://llm-stream-reset", (ev) => {
        if (ev.request_id !== activeReqRef.current) return;
        setStreamText("");
      }),
      api.onEvent<{ request_id: string; trace: AiToolCallTrace }>(
        "pulse://llm-stream-tool",
        (ev) => {
          if (ev.request_id !== activeReqRef.current) return;
          setStreamTools((prev) => [...prev, ev.trace]);
          setStreamText("");
          void refreshProductivity();
          scrollRef.current?.scrollTo({ top: scrollRef.current.scrollHeight, behavior: "auto" });
        }
      ),
      api.onEvent<LlmStreamDoneEvent>("pulse://llm-stream-done", (ev) => {
        if (ev.request_id !== activeReqRef.current) return;
        activeReqRef.current = null;
        setSending(false);
        setStreamText("");
        setStreamTools([]);
        if (ev.stats && ev.stats.tokens > 0) {
          setStreamStats({ tok_per_sec: ev.stats.tok_per_sec, ttft_ms: ev.stats.ttft_ms });
        }
        setMessages((prev) => [...prev, ev.message]);
        void refreshProductivity();
        window.setTimeout(() => {
          scrollRef.current?.scrollTo({ top: scrollRef.current.scrollHeight, behavior: "smooth" });
        }, 40);
      }),
    ];
    return () => {
      unsubs.forEach((p) => p.then((fn) => fn()).catch(() => {}));
    };
  }, [refreshProductivity]);

  const sendMessage = async (textOverride?: string) => {
    const content = (textOverride ?? input).trim();
    if (!content || sending) return;
    const userMsg: AiChatMessage = {
      role: "user",
      content,
      timestamp: new Date().toISOString(),
    };
    const nextHistory = [...messages, userMsg];
    const reqId = `drawer-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
    activeReqRef.current = reqId;
    setMessages(nextHistory);
    setInput("");
    setSending(true);
    setStreamText("");
    setStreamTools([]);
    window.setTimeout(() => {
      scrollRef.current?.scrollTo({ top: scrollRef.current.scrollHeight, behavior: "smooth" });
    }, 30);

    try {
      const resolvedMsg = await api.aiChatStream(nextHistory, enableMcp, {
        fastMode,
        requestId: reqId,
      });
      if (activeReqRef.current === reqId) {
        activeReqRef.current = null;
        setSending(false);
        setStreamText("");
        setStreamTools([]);
        setMessages((prev) => [...prev, resolvedMsg]);
        void refreshProductivity();
      }
    } catch (e) {
      if (activeReqRef.current === reqId) {
        activeReqRef.current = null;
        setSending(false);
        setStreamText("");
        setStreamTools([]);
        setMessages((prev) => [
          ...prev,
          {
            role: "assistant",
            content: `Request failed: ${String(e)}`,
            timestamp: new Date().toISOString(),
          },
        ]);
      }
    }
  };

  const localLive = localLlmStatus?.state === "ready";

  return (
    <AnimatePresence>
      {aiDrawerOpen && (
        <motion.div
          variants={backdropVariants}
          initial="initial"
          animate="animate"
          exit="exit"
          className="fixed inset-0 z-40 flex justify-end"
          style={{ backgroundColor: "rgba(0,0,0,0.44)", backdropFilter: "blur(4px)" }}
          onClick={() => setAiDrawerOpen(false)}
        >
          <motion.div
            variants={drawerVariants}
            initial="initial"
            animate="animate"
            exit="exit"
            className="w-[min(600px,94vw)] h-full border-l flex flex-col"
            style={{
              backgroundColor: "var(--bg-elevated)",
              borderColor: "var(--border-strong)",
              boxShadow: "var(--shadow-elevated)",
            }}
            onClick={(e) => e.stopPropagation()}
          >
        {/* Header */}
        <div
          className="px-4 py-3 border-b flex items-center justify-between"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          <div className="flex items-center gap-2">
            <div
              className="w-7 h-7 rounded-lg flex items-center justify-center text-white"
              style={{ backgroundColor: "var(--accent)" }}
            >
              <Bot className="w-4 h-4" />
            </div>
            <div>
              <div className="text-xs font-semibold">Pulse AI &amp; MCP Command</div>
              <div className="text-[10px] font-mono" style={{ color: "var(--text-muted)" }}>
                {localLive
                  ? `Local GPU · ${localLlmStatus?.active_model_name}${streamStats ? ` · ${streamStats.tok_per_sec} tok/s` : ""}`
                  : `${settings.ai_provider} · ${settings.ai_model || "default"} · ${
                      settings.has_api_key || settings.ai_provider === "ollama"
                        ? "Ready"
                        : "Offline Slash Mode"
                    }`}
              </div>
            </div>
          </div>

          <div className="flex items-center gap-1">
            <button
              onClick={() => {
                setAiDrawerOpen(false);
                setSection("local_ai");
              }}
              className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[10.5px] font-medium hover:bg-white/10 cursor-pointer"
              style={{ borderColor: "var(--border-subtle)", color: "var(--accent-hover)" }}
              title="Open Local GPU AI Studio (Ornith-1.5 9B / Qwen 3.5 9B / HuggingFace)"
            >
              <Brain className="w-3 h-3" />
              Local AI
            </button>
            <button
              onClick={() => {
                setAiDrawerOpen(false);
                setSettingsOpen(true);
              }}
              className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
              style={{ color: "var(--text-muted)" }}
              title="Configure AI Provider & API Keychain"
            >
              <Settings className="w-3.5 h-3.5" />
            </button>
            <button
              onClick={() => setAiDrawerOpen(false)}
              className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
              style={{ color: "var(--text-muted)" }}
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>

        {/* MCP Tool Toggle Bar */}
        <div
          className="px-4 py-2 border-b flex items-center justify-between text-[11px]"
          style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
        >
          <span className="flex items-center gap-1.5" style={{ color: "var(--text-secondary)" }}>
            <Cpu className="w-3.5 h-3.5 text-emerald-400" />
            Live Tasks + {mcpTools.length} MCP Tools
          </span>
          <div className="flex items-center gap-2">
            <button
              onClick={() => setFastMode((v) => !v)}
              className="flex items-center gap-1 px-1.5 py-0.5 rounded-md border text-[10px] cursor-pointer"
              style={{
                borderColor: fastMode ? "rgba(16,185,129,0.4)" : "rgba(168,85,247,0.4)",
                color: fastMode ? "#34D399" : "#C084FC",
              }}
              title="Toggle Instant Direct vs Deep Thinking"
            >
              <Zap className="w-2.5 h-2.5" />
              {fastMode ? "Instant" : "Think"}
            </button>
            <label className="flex items-center gap-1.5 cursor-pointer">
              <input
                type="checkbox"
                checked={enableMcp}
                onChange={(e) => setEnableMcp(e.target.checked)}
                className="accent-indigo-500"
              />
              <span style={{ color: "var(--text-muted)" }}>MCP</span>
            </label>
          </div>
        </div>

        {/* Messages */}
        <div ref={scrollRef} className="flex-1 overflow-y-auto p-4 space-y-3">
          {messages.map((m, idx) => (
            <motion.div
              key={idx}
              initial={{ opacity: 0, y: 8, scale: 0.98 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              transition={springs.snappy}
              className={`flex flex-col ${m.role === "user" ? "items-end" : "items-start"}`}
            >
              <div
                className="max-w-[94%] rounded-2xl px-3.5 py-2.5 selectable"
                style={{
                  backgroundColor:
                    m.role === "user" ? "var(--accent)" : "var(--bg-surface)",
                  color: m.role === "user" ? "#FFFFFF" : "var(--text-primary)",
                  border: m.role === "user" ? "none" : "1px solid var(--border-subtle)",
                }}
              >
                <MarkdownRenderer content={m.content} compact inverted={m.role === "user"} />
              </div>

              {m.tool_calls && m.tool_calls.length > 0 && (
                <div className="mt-1.5 w-full space-y-1.5">
                  {m.tool_calls.map((tc, i) => {
                    const card = !tc.is_error ? extractActionCard(tc.result) : null;
                    const uiRes = !tc.is_error ? extractMcpUiResource(tc.result) : null;
                    const srv = uiRes
                      ? mcpServers.find((s) => s.name === tc.server_name)
                      : undefined;
                    return (
                      <React.Fragment key={i}>
                        <div
                          className="px-2.5 py-1.5 rounded-lg border text-[10.5px] font-mono flex items-center gap-2"
                          style={{
                            backgroundColor: "var(--code-bg)",
                            borderColor: tc.is_error
                              ? "rgba(244,63,94,0.4)"
                              : "var(--border-subtle)",
                            color: "var(--text-muted)",
                          }}
                        >
                          <Wrench className="w-3 h-3 text-emerald-400 shrink-0" />
                          <span className="text-emerald-400">{tc.server_name}</span>
                          <span>→</span>
                          <span style={{ color: "var(--text-primary)" }}>{tc.tool_name}</span>
                        </div>
                        {card && <AiActionCard card={card} />}
                        {uiRes && (
                          <SandboxedWidgetFrame
                            title={uiRes.title || `${tc.server_name}: ${tc.tool_name}`}
                            serverId={srv?.id}
                            resourceUri={uiRes.resourceUri}
                            badge="MCP App"
                            defaultHeight={220}
                          />
                        )}
                      </React.Fragment>
                    );
                  })}
                </div>
              )}
            </motion.div>
          ))}
          {sending && (
            <div className="flex flex-col items-start">
              <div
                className="max-w-[94%] rounded-2xl px-3.5 py-2.5 border space-y-1.5"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--accent-border)" }}
              >
                {streamTools.length > 0 && (
                  <div className="flex flex-wrap gap-1">
                    {streamTools.map((tc, i) => (
                      <span
                        key={i}
                        className="px-1.5 py-0.5 rounded border font-mono text-[9.5px] flex items-center gap-1"
                        style={{ backgroundColor: "var(--code-bg)", borderColor: "var(--border-subtle)" }}
                      >
                        <Wrench className="w-2.5 h-2.5 text-emerald-400" />
                        <span>{tc.tool_name}</span>
                      </span>
                    ))}
                  </div>
                )}
                {streamText ? (
                  <MarkdownRenderer content={streamText} compact />
                ) : (
                  <span className="flex items-center gap-2 text-xs" style={{ color: "var(--text-muted)" }}>
                    <Sparkles className="w-3.5 h-3.5 animate-pulse" style={{ color: "var(--accent)" }} />
                    {streamTools.length > 0
                      ? `Ran ${streamTools.length} tool(s) — summarizing...`
                      : "Generating & checking live tasks..."}
                  </span>
                )}
              </div>
            </div>
          )}
        </div>

        {/* Quick Prompts */}
        <div className="px-4 pb-2 flex flex-wrap gap-1.5">
          {QUICK_PROMPTS.map((qp) => (
            <button
              key={qp}
              onClick={() => void sendMessage(qp)}
              className="px-2 py-1 rounded-lg border text-[10.5px] truncate max-w-full cursor-pointer hover:bg-white/5"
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

        {/* Input */}
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void sendMessage();
          }}
          className="p-3.5 border-t flex items-end gap-2"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          <AutoGrowTextarea
            value={input}
            minRows={1}
            maxHeight={160}
            submitOnEnter
            onChange={(e) => setInput(e.target.value)}
            onEnterSubmit={() => {
              if (!sending && input.trim()) {
                void sendMessage();
              }
            }}
            placeholder="Ask Pulse AI or type /plan, /stats, /add... (Shift+Enter for new line)"
            className="flex-1 rounded-xl border px-3.5 py-2.5 text-[13px] leading-relaxed outline-none focus:border-[var(--accent-border)]"
            style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
          />
          {sending ? (
            <button
              type="button"
              onClick={() => void api.stopAiStream()}
              className="p-2.5 rounded-xl bg-rose-500 text-white cursor-pointer shrink-0"
              title="Stop generation"
            >
              <Square className="w-4 h-4" />
            </button>
          ) : (
            <button
              type="submit"
              disabled={!input.trim()}
              className="p-2.5 rounded-xl text-white cursor-pointer disabled:opacity-40 shrink-0"
              style={{ backgroundColor: "var(--accent)" }}
            >
              <Send className="w-4 h-4" />
            </button>
          )}
        </form>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
