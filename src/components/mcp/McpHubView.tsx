import React, { useMemo, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  Check,
  Code2,
  Copy,
  Cpu,
  Database,
  Play,
  Plug,
  PlugZap,
  Plus,
  Power,
  RefreshCw,
  Server,
  Sparkles,
  Terminal,
  Trash2,
  Upload,
  Workflow,
  Wrench,
} from "lucide-react";
import { springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type { McpMacroRunResult, McpMacroStep, McpToolInfo } from "../../types";

interface PresetTemplate {
  key: string;
  name: string;
  desc: string;
  transport: "stdio" | "http";
  command?: string;
  args?: string[];
  url?: string;
  envHint?: Record<string, string>;
}

const MCP_PRESETS: PresetTemplate[] = [
  {
    key: "pulse-self",
    name: "Pulse Built-in (Loopback)",
    desc: "Connect Pulse's MCP Client to its own local Streamable HTTP server for live inspection.",
    transport: "http",
    url: "http://127.0.0.1:41937/mcp",
  },
  {
    key: "filesystem",
    name: "Filesystem MCP",
    desc: "Read, write, and search local files safely via @modelcontextprotocol/server-filesystem.",
    transport: "stdio",
    command: "npx",
    args: ["-y", "@modelcontextprotocol/server-filesystem", "."],
  },
  {
    key: "memory",
    name: "Knowledge Graph Memory",
    desc: "Persistent entity/relation memory graph via @modelcontextprotocol/server-memory.",
    transport: "stdio",
    command: "npx",
    args: ["-y", "@modelcontextprotocol/server-memory"],
  },
  {
    key: "github",
    name: "GitHub MCP",
    desc: "Manage issues, PRs, branches, and repos via @modelcontextprotocol/server-github.",
    transport: "stdio",
    command: "npx",
    args: ["-y", "@modelcontextprotocol/server-github"],
    envHint: { GITHUB_PERSONAL_ACCESS_TOKEN: "" },
  },
  {
    key: "fetch",
    name: "Web Fetch MCP",
    desc: "Fetch and convert web pages to clean Markdown via uvx mcp-server-fetch.",
    transport: "stdio",
    command: "uvx",
    args: ["mcp-server-fetch"],
  },
  {
    key: "brave",
    name: "Brave Web Search",
    desc: "Real-time web & local search via @modelcontextprotocol/server-brave-search.",
    transport: "stdio",
    command: "npx",
    args: ["-y", "@modelcontextprotocol/server-brave-search"],
    envHint: { BRAVE_API_KEY: "" },
  },
];

export const McpHubView: React.FC = () => {
  const {
    mcpServers,
    mcpTools,
    mcpResources,
    mcpPrompts,
    mcpLogs,
    mcpMacros,
    builtinMcp,
    refreshMcp,
    pushToast,
  } = usePulse();

  const [tab, setTab] = useState<"servers" | "inspector" | "macros" | "builtin" | "logs">("servers");
  const [macroOutput, setMacroOutput] = useState<McpMacroRunResult | null>(null);
  const [runningMacroId, setRunningMacroId] = useState<string | null>(null);
  const [creatingMacro, setCreatingMacro] = useState(false);
  const [macroName, setMacroName] = useState("");
  const [macroDesc, setMacroDesc] = useState("");
  const [macroSchedule, setMacroSchedule] = useState("");
  const [macroToolName, setMacroToolName] = useState("pulse_list_tasks");
  const [macroToolArgs, setMacroToolArgs] = useState('{"horizon":"today"}');
  const [macroStepsDraft, setMacroStepsDraft] = useState<McpMacroStep[]>([]);
  const [showAddForm, setShowAddForm] = useState(false);
  const [showJsonImport, setShowJsonImport] = useState(false);
  const [rawJson, setRawJson] = useState(
    '{\n  "mcpServers": {\n    "memory": {\n      "command": "npx",\n      "args": ["-y", "@modelcontextprotocol/server-memory"]\n    }\n  }\n}'
  );

  // Add/Edit form fields
  const [formName, setFormName] = useState("");
  const [formTransport, setFormTransport] = useState<"stdio" | "http">("stdio");
  const [formCmd, setFormCmd] = useState("npx");
  const [formArgs, setFormArgs] = useState("-y @modelcontextprotocol/server-memory");
  const [formUrl, setFormUrl] = useState("http://127.0.0.1:41937/mcp");
  const [formEnv, setFormEnv] = useState("{}");

  // Inspector state
  const [inspectKind, setInspectKind] = useState<"tools" | "resources" | "prompts">("tools");
  const [selectedTool, setSelectedTool] = useState<McpToolInfo | null>(null);
  const [toolFormValues, setToolFormValues] = useState<Record<string, string>>({});
  const [toolRawArgs, setToolRawArgs] = useState("{}");
  const [useRawJsonArgs, setUseRawJsonArgs] = useState(false);
  const [execResult, setExecResult] = useState<string | null>(null);
  const [execLoading, setExecLoading] = useState(false);
  const [connectingId, setConnectingId] = useState<string | null>(null);
  const [copiedSnippet, setCopiedSnippet] = useState<string | null>(null);

  const activeTool = selectedTool ?? mcpTools[0] ?? null;

  const schemaProps = useMemo(() => {
    if (!activeTool) return [];
    const schema = activeTool.input_schema as {
      properties?: Record<string, { type?: string; description?: string }>;
      required?: string[];
    };
    const props = schema?.properties ?? {};
    const req = new Set(schema?.required ?? []);
    return Object.entries(props).map(([key, def]) => ({
      key,
      type: def?.type || "string",
      description: def?.description || "",
      required: req.has(key),
    }));
  }, [activeTool]);

  const handleSaveServer = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!formName.trim()) return;
    let parsedEnv: Record<string, string> = {};
    try {
      parsedEnv = JSON.parse(formEnv || "{}");
    } catch {
      pushToast("Env must be valid JSON object", "error");
      return;
    }
    await api.upsertMcpServer({
      name: formName.trim(),
      transport: formTransport,
      command: formTransport === "stdio" ? formCmd.trim() : null,
      args: formTransport === "stdio" ? formArgs.split(/\s+/).filter(Boolean) : [],
      env: parsedEnv,
      url: formTransport === "http" ? formUrl.trim() : null,
      headers: {},
      enabled: true,
      auto_restart: true,
    });
    await refreshMcp();
    setShowAddForm(false);
    setFormName("");
    pushToast(`Saved MCP server "${formName.trim()}"`, "success");
  };

  const handleAddPreset = async (p: PresetTemplate) => {
    const targetUrl =
      p.key === "pulse-self" && builtinMcp ? builtinMcp.http_endpoint : p.url ?? null;
    const saved = await api.upsertMcpServer({
      name: p.name,
      transport: p.transport,
      command: p.command ?? null,
      args: p.args ?? [],
      env: p.envHint ?? {},
      url: targetUrl,
      headers: {},
      enabled: true,
      auto_restart: true,
      preset_key: p.key,
    });
    await refreshMcp();
    pushToast(`Added preset "${saved.name}"`, "success");
    if (p.key === "pulse-self") {
      void handleConnect(saved.id);
    }
  };

  const handleConnect = async (id: string) => {
    setConnectingId(id);
    try {
      const updated = await api.connectMcpServer(id);
      await refreshMcp();
      pushToast(
        `Connected "${updated.name}" (${updated.tool_count} tools, ${updated.resource_count} resources)`,
        "success"
      );
    } catch (e) {
      await refreshMcp();
      pushToast(`MCP connect error: ${String(e)}`, "error");
    } finally {
      setConnectingId(null);
    }
  };

  const handleExecuteTool = async () => {
    if (!activeTool) return;
    setExecLoading(true);
    setExecResult(null);
    try {
      let argsObj: Record<string, unknown> = {};
      if (useRawJsonArgs) {
        argsObj = JSON.parse(toolRawArgs || "{}");
      } else {
        for (const prop of schemaProps) {
          const val = toolFormValues[prop.key];
          if (val === undefined || val === "") continue;
          if (prop.type === "integer" || prop.type === "number") {
            argsObj[prop.key] = Number(val);
          } else if (prop.type === "boolean") {
            argsObj[prop.key] = val === "true";
          } else if (prop.type === "object" || prop.type === "array") {
            argsObj[prop.key] = JSON.parse(val);
          } else {
            argsObj[prop.key] = val;
          }
        }
      }
      const res = await api.callMcpTool(activeTool.server_id, activeTool.name, argsObj);
      setExecResult(JSON.stringify(res, null, 2));
    } catch (e) {
      setExecResult(`Error: ${String(e)}`);
    } finally {
      setExecLoading(false);
    }
  };

  const httpSnippet = JSON.stringify(
    {
      mcpServers: {
        pulse: {
          url: builtinMcp?.http_endpoint ?? "http://127.0.0.1:41937/mcp",
        },
      },
    },
    null,
    2
  );

  const stdioSnippet = JSON.stringify(
    {
      mcpServers: {
        pulse: {
          command: builtinMcp?.executable_path ?? "pulse.exe",
          args: ["--mcp-stdio"],
        },
      },
    },
    null,
    2
  );

  const copyText = (key: string, value: string) => {
    void navigator.clipboard.writeText(value);
    setCopiedSnippet(key);
    pushToast("Copied MCP client configuration", "success");
    window.setTimeout(() => setCopiedSnippet(null), 1800);
  };

  return (
    <div className="h-full flex flex-col overflow-hidden px-6 py-5 gap-4">
      {/* Header + Sub-Tabs */}
      <div className="flex flex-wrap items-center justify-between gap-3 shrink-0">
        <div>
          <h1 className="text-xl font-semibold tracking-tight flex items-center gap-2">
            <Cpu className="w-5 h-5" style={{ color: "var(--accent)" }} />
            Native Rust MCP Engine
          </h1>
          <p className="text-xs mt-0.5" style={{ color: "var(--text-muted)" }}>
            Bidirectional Model Context Protocol host &amp; local productivity server (Stdio + Streamable HTTP).
          </p>
        </div>

        <div
          className="flex items-center p-1 rounded-xl border gap-1"
          style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
        >
          {(
            [
              { id: "servers", label: `Servers (${mcpServers.length})`, icon: <Server className="w-3.5 h-3.5" /> },
              { id: "inspector", label: `Inspector (${mcpTools.length})`, icon: <Wrench className="w-3.5 h-3.5" /> },
              { id: "macros", label: `Macros (${mcpMacros.length})`, icon: <Workflow className="w-3.5 h-3.5" /> },
              { id: "builtin", label: "Built-in Server", icon: <Sparkles className="w-3.5 h-3.5" /> },
              { id: "logs", label: `JSON-RPC Logs (${mcpLogs.length})`, icon: <Terminal className="w-3.5 h-3.5" /> },
            ] as const
          ).map((t) => {
            const active = tab === t.id;
            return (
              <button
                key={t.id}
                onClick={() => setTab(t.id)}
                className="relative flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium transition-colors cursor-pointer"
                style={{
                  color: active ? "var(--accent-hover)" : "var(--text-secondary)",
                }}
              >
                {active && (
                  <motion.span
                    layoutId="mcp-tab-pill"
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
      </div>

      {/* TAB 1: EXTERNAL SERVERS & PRESET CATALOG */}
      {tab === "servers" && (
        <div className="flex-1 overflow-y-auto space-y-5 pr-1">
          <div className="flex flex-wrap items-center gap-2">
            <button
              onClick={() => {
                setShowAddForm(!showAddForm);
                setShowJsonImport(false);
              }}
              className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl text-xs font-semibold text-white cursor-pointer"
              style={{ backgroundColor: "var(--accent)" }}
            >
              <Plus className="w-3.5 h-3.5" /> Add MCP Server
            </button>
            <button
              onClick={() => {
                setShowJsonImport(!showJsonImport);
                setShowAddForm(false);
              }}
              className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl border text-xs font-medium cursor-pointer hover:bg-white/5"
              style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
            >
              <Upload className="w-3.5 h-3.5" /> Import `mcpServers` JSON
            </button>
            <button
              onClick={() => void refreshMcp()}
              className="flex items-center gap-1.5 px-3 py-2 rounded-xl border text-xs cursor-pointer hover:bg-white/5"
              style={{ borderColor: "var(--border-subtle)", color: "var(--text-muted)" }}
            >
              <RefreshCw className="w-3.5 h-3.5" /> Refresh
            </button>
          </div>

          <AnimatePresence initial={false}>
            {showAddForm && (
              <motion.form
                key="add-mcp-form"
                initial={{ opacity: 0, y: -6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -6 }}
                transition={springs.layout}
                onSubmit={handleSaveServer}
                className="rounded-2xl border p-4 space-y-3"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--accent-border)" }}
              >
              <div className="grid grid-cols-1 md:grid-cols-2 gap-3 text-xs">
                <input
                  required
                  value={formName}
                  onChange={(e) => setFormName(e.target.value)}
                  placeholder="Server display name (e.g., Local Filesystem)"
                  className="rounded-xl border px-3 py-2 outline-none"
                  style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                />
                <select
                  value={formTransport}
                  onChange={(e) => setFormTransport(e.target.value as "stdio" | "http")}
                  className="rounded-xl border px-3 py-2 outline-none"
                  style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                >
                  <option value="stdio">Local Process (stdio)</option>
                  <option value="http">Remote / Local Streamable HTTP</option>
                </select>

                {formTransport === "stdio" ? (
                  <>
                    <input
                      value={formCmd}
                      onChange={(e) => setFormCmd(e.target.value)}
                      placeholder="Command (npx, uvx, node, binary path)"
                      className="rounded-xl border px-3 py-2 font-mono outline-none"
                      style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                    />
                    <input
                      value={formArgs}
                      onChange={(e) => setFormArgs(e.target.value)}
                      placeholder="Args (space separated)"
                      className="rounded-xl border px-3 py-2 font-mono outline-none"
                      style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                    />
                    <input
                      value={formEnv}
                      onChange={(e) => setFormEnv(e.target.value)}
                      placeholder='Env JSON, e.g. {"GITHUB_PERSONAL_ACCESS_TOKEN":"..."}'
                      className="md:col-span-2 rounded-xl border px-3 py-2 font-mono outline-none"
                      style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                    />
                  </>
                ) : (
                  <input
                    value={formUrl}
                    onChange={(e) => setFormUrl(e.target.value)}
                    placeholder="https://example.com/mcp or http://127.0.0.1:41937/mcp"
                    className="md:col-span-2 rounded-xl border px-3 py-2 font-mono outline-none"
                    style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                  />
                )}
              </div>
              <div className="flex justify-end gap-2">
                <button type="button" onClick={() => setShowAddForm(false)} className="px-3 py-1.5 text-xs cursor-pointer" style={{ color: "var(--text-muted)" }}>
                  Cancel
                </button>
                <button type="submit" className="px-4 py-1.5 rounded-xl text-xs font-semibold text-white cursor-pointer" style={{ backgroundColor: "var(--accent)" }}>
                  Save Server
                </button>
              </div>
              </motion.form>
            )}
          </AnimatePresence>

          <AnimatePresence initial={false}>
            {showJsonImport && (
              <motion.div
                key="json-import-form"
                initial={{ opacity: 0, y: -6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -6 }}
                transition={springs.layout}
                className="rounded-2xl border p-4 space-y-3"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--accent-border)" }}
              >
              <div className="text-xs font-medium">Paste standard Claude Desktop / Cursor `mcpServers` JSON:</div>
              <textarea
                value={rawJson}
                onChange={(e) => setRawJson(e.target.value)}
                rows={6}
                className="w-full rounded-xl border p-3 font-mono text-xs outline-none"
                style={{ backgroundColor: "var(--code-bg)", borderColor: "var(--border-subtle)" }}
              />
              <div className="flex justify-end gap-2">
                <button onClick={() => setShowJsonImport(false)} className="px-3 py-1.5 text-xs cursor-pointer" style={{ color: "var(--text-muted)" }}>
                  Cancel
                </button>
                <button
                  onClick={async () => {
                    try {
                      const imported = await api.importMcpJson(rawJson);
                      await refreshMcp();
                      setShowJsonImport(false);
                      pushToast(`Imported ${imported.length} MCP server(s)`, "success");
                    } catch (e) {
                      pushToast(String(e), "error");
                    }
                  }}
                  className="px-4 py-1.5 rounded-xl text-xs font-semibold text-white cursor-pointer"
                  style={{ backgroundColor: "var(--accent)" }}
                >
                  Import Servers
                </button>
              </div>
              </motion.div>
            )}
          </AnimatePresence>

          {/* Configured Server Cards */}
          <div className="space-y-2.5">
            <h2 className="text-xs font-semibold uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
              Configured Servers ({mcpServers.length})
            </h2>
            {mcpServers.length === 0 ? (
              <div
                className="rounded-2xl border border-dashed p-8 text-center text-xs space-y-1.5"
                style={{ borderColor: "var(--border-strong)", color: "var(--text-muted)" }}
              >
                <Plug className="w-7 h-7 mx-auto opacity-40" />
                <div className="font-medium" style={{ color: "var(--text-primary)" }}>
                  No external MCP servers configured yet
                </div>
                <p>Click a one-click preset below (try <strong>Pulse Built-in Loopback</strong> right now!) or import JSON.</p>
              </div>
            ) : (
              <div className="grid grid-cols-1 lg:grid-cols-2 gap-3">
                {mcpServers.map((s) => {
                  const isConnected = s.status === "connected";
                  const isConnecting = connectingId === s.id || s.status === "connecting";
                  const statusColor = isConnected
                    ? "#10B981"
                    : s.status === "error"
                      ? "#F43F5E"
                      : isConnecting
                        ? "#F59E0B"
                        : "var(--text-muted)";

                  return (
                    <div
                      key={s.id}
                      className="rounded-2xl border p-4 space-y-3"
                      style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                    >
                      <div className="flex items-start justify-between gap-2">
                        <div className="min-w-0">
                          <div className="flex items-center gap-2">
                            <span
                              className="w-2.5 h-2.5 rounded-full shrink-0"
                              style={{
                                backgroundColor: statusColor,
                                boxShadow: isConnected ? "0 0 8px #10B981" : undefined,
                              }}
                            />
                            <span className="text-sm font-semibold truncate">{s.name}</span>
                            <span className="font-mono text-[10px] uppercase px-1.5 py-0.5 rounded bg-white/5 opacity-70">
                              {s.transport}
                            </span>
                          </div>
                          <div className="font-mono text-[11px] truncate mt-1" style={{ color: "var(--text-muted)" }}>
                            {s.transport === "http"
                              ? s.url
                              : `${s.command ?? ""} ${s.args.join(" ")}`}
                          </div>
                        </div>

                        <div className="flex items-center gap-1.5 shrink-0">
                          {isConnected ? (
                            <button
                              onClick={async () => {
                                await api.disconnectMcpServer(s.id);
                                await refreshMcp();
                              }}
                              className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg border text-xs font-medium text-rose-400 cursor-pointer hover:bg-rose-500/10"
                              style={{ borderColor: "rgba(244,63,94,0.35)" }}
                            >
                              <Power className="w-3 h-3" /> Disconnect
                            </button>
                          ) : (
                            <button
                              disabled={isConnecting}
                              onClick={() => void handleConnect(s.id)}
                              className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg text-xs font-semibold text-white cursor-pointer disabled:opacity-50"
                              style={{ backgroundColor: "var(--accent)" }}
                            >
                              <PlugZap className="w-3 h-3" />
                              {isConnecting ? "Connecting..." : "Connect"}
                            </button>
                          )}
                          <button
                            onClick={async () => {
                              await api.deleteMcpServer(s.id);
                              await refreshMcp();
                            }}
                            className="p-1.5 rounded-lg hover:bg-rose-500/15 hover:text-rose-400 cursor-pointer"
                            style={{ color: "var(--text-muted)" }}
                          >
                            <Trash2 className="w-3.5 h-3.5" />
                          </button>
                        </div>
                      </div>

                      {s.last_error && (
                        <div className="text-[11px] font-mono px-2.5 py-1.5 rounded-lg bg-rose-500/10 text-rose-300 break-all">
                          {s.last_error}
                        </div>
                      )}

                      <div className="flex items-center justify-between text-[11px] font-mono pt-1 border-t" style={{ borderColor: "var(--border-subtle)", color: "var(--text-muted)" }}>
                        <span>
                          {s.tool_count} tools · {s.resource_count} resources · {s.prompt_count} prompts
                        </span>
                        {isConnected && (
                          <button
                            onClick={() => setTab("inspector")}
                            className="hover:underline cursor-pointer"
                            style={{ color: "var(--accent-hover)" }}
                          >
                            Inspect Tools →
                          </button>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>

          {/* One-Click Preset Catalog */}
          <div className="space-y-2.5">
            <h2 className="text-xs font-semibold uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
              One-Click Preset Catalog
            </h2>
            <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-3">
              {MCP_PRESETS.map((p) => (
                <div
                  key={p.key}
                  className="rounded-2xl border p-3.5 flex flex-col justify-between gap-2.5"
                  style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                >
                  <div>
                    <div className="flex items-center justify-between">
                      <span className="text-xs font-semibold">{p.name}</span>
                      <span className="text-[10px] font-mono uppercase opacity-60">{p.transport}</span>
                    </div>
                    <p className="text-[11px] mt-1 leading-relaxed" style={{ color: "var(--text-muted)" }}>
                      {p.desc}
                    </p>
                  </div>
                  <button
                    onClick={() => void handleAddPreset(p)}
                    className="w-full py-1.5 rounded-lg border text-xs font-medium cursor-pointer hover:bg-white/5"
                    style={{ borderColor: "var(--border-subtle)", color: "var(--accent-hover)" }}
                  >
                    + Add {p.key === "pulse-self" ? "& Connect" : "Template"}
                  </button>
                </div>
              ))}
            </div>
          </div>
        </div>
      )}

      {/* TAB 2: INTERACTIVE TOOL / RESOURCE / PROMPT INSPECTOR */}
      {tab === "inspector" && (
        <div className="flex-1 grid grid-cols-1 lg:grid-cols-12 gap-4 min-h-0">
          <div
            className="lg:col-span-5 rounded-2xl border p-3 flex flex-col min-h-0"
            style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
          >
            <div className="flex items-center gap-1 mb-3">
              {(
                [
                  { id: "tools", label: `Tools (${mcpTools.length})` },
                  { id: "resources", label: `Resources (${mcpResources.length})` },
                  { id: "prompts", label: `Prompts (${mcpPrompts.length})` },
                ] as const
              ).map((k) => (
                <button
                  key={k.id}
                  onClick={() => setInspectKind(k.id)}
                  className="flex-1 py-1.5 rounded-lg text-xs font-medium cursor-pointer"
                  style={{
                    backgroundColor: inspectKind === k.id ? "var(--accent-soft)" : "transparent",
                    color: inspectKind === k.id ? "var(--accent-hover)" : "var(--text-muted)",
                  }}
                >
                  {k.label}
                </button>
              ))}
            </div>

            <div className="flex-1 overflow-y-auto space-y-1.5">
              {inspectKind === "tools" &&
                (mcpTools.length === 0 ? (
                  <div className="text-center py-10 text-xs" style={{ color: "var(--text-muted)" }}>
                    Connect an MCP server (such as Pulse Built-in Loopback) to inspect and execute its tools.
                  </div>
                ) : (
                  mcpTools.map((t) => {
                    const sel = activeTool?.server_id === t.server_id && activeTool?.name === t.name;
                    return (
                      <button
                        key={`${t.server_id}-${t.name}`}
                        onClick={() => {
                          setSelectedTool(t);
                          setToolFormValues({});
                          setToolRawArgs("{}");
                          setExecResult(null);
                        }}
                        className="w-full text-left px-3 py-2.5 rounded-xl border transition-all cursor-pointer"
                        style={{
                          backgroundColor: sel ? "var(--accent-soft)" : "var(--bg-canvas)",
                          borderColor: sel ? "var(--accent-border)" : "var(--border-subtle)",
                        }}
                      >
                        <div className="flex items-center justify-between gap-2">
                          <span className="font-mono text-xs font-semibold truncate">{t.name}</span>
                          <span className="text-[10px] font-mono opacity-55 shrink-0">{t.server_name}</span>
                        </div>
                        {t.description && (
                          <p className="text-[11px] line-clamp-2 mt-0.5" style={{ color: "var(--text-muted)" }}>
                            {t.description}
                          </p>
                        )}
                      </button>
                    );
                  })
                ))}

              {inspectKind === "resources" &&
                mcpResources.map((r) => (
                  <div
                    key={`${r.server_id}-${r.uri}`}
                    className="p-3 rounded-xl border space-y-1.5"
                    style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-xs font-semibold flex items-center gap-1.5">
                        <Database className="w-3.5 h-3.5 text-cyan-400" />
                        {r.name}
                      </span>
                      <button
                        onClick={async () => {
                          setExecLoading(true);
                          try {
                            const out = await api.readMcpResource(r.server_id, r.uri);
                            setExecResult(JSON.stringify(out, null, 2));
                          } catch (e) {
                            setExecResult(String(e));
                          } finally {
                            setExecLoading(false);
                          }
                        }}
                        className="px-2 py-1 rounded-md text-[10.5px] font-medium text-white cursor-pointer"
                        style={{ backgroundColor: "var(--accent)" }}
                      >
                        Read
                      </button>
                    </div>
                    <div className="font-mono text-[10.5px] opacity-60">{r.uri}</div>
                  </div>
                ))}

              {inspectKind === "prompts" &&
                mcpPrompts.map((p) => (
                  <div
                    key={`${p.server_id}-${p.name}`}
                    className="p-3 rounded-xl border space-y-1.5"
                    style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="font-mono text-xs font-semibold">{p.name}</span>
                      <button
                        onClick={async () => {
                          setExecLoading(true);
                          try {
                            const out = await api.getMcpPrompt(p.server_id, p.name, {});
                            setExecResult(JSON.stringify(out, null, 2));
                          } catch (e) {
                            setExecResult(String(e));
                          } finally {
                            setExecLoading(false);
                          }
                        }}
                        className="px-2 py-1 rounded-md text-[10.5px] font-medium text-white cursor-pointer"
                        style={{ backgroundColor: "var(--accent)" }}
                      >
                        Render
                      </button>
                    </div>
                    <p className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                      {p.description}
                    </p>
                  </div>
                ))}
            </div>
          </div>

          {/* Right Execution Form & Live Response */}
          <div
            className="lg:col-span-7 rounded-2xl border p-4 flex flex-col min-h-0 space-y-3"
            style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
          >
            {activeTool && inspectKind === "tools" ? (
              <>
                <div className="flex items-start justify-between gap-2">
                  <div>
                    <h3 className="font-mono text-sm font-semibold">{activeTool.name}</h3>
                    <p className="text-xs mt-0.5" style={{ color: "var(--text-muted)" }}>
                      {activeTool.description}
                    </p>
                  </div>
                  <button
                    onClick={() => setUseRawJsonArgs(!useRawJsonArgs)}
                    className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[11px] cursor-pointer"
                    style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                  >
                    <Code2 className="w-3 h-3" />
                    {useRawJsonArgs ? "Schema Form" : "Raw JSON"}
                  </button>
                </div>

                {useRawJsonArgs ? (
                  <textarea
                    value={toolRawArgs}
                    onChange={(e) => setToolRawArgs(e.target.value)}
                    rows={5}
                    className="w-full rounded-xl border p-3 font-mono text-xs outline-none"
                    style={{ backgroundColor: "var(--code-bg)", borderColor: "var(--border-subtle)" }}
                  />
                ) : (
                  <div className="space-y-2.5 max-h-48 overflow-y-auto pr-1">
                    {schemaProps.length === 0 ? (
                      <div className="text-xs italic" style={{ color: "var(--text-muted)" }}>
                        This tool takes no parameters.
                      </div>
                    ) : (
                      schemaProps.map((prop) => (
                        <label key={prop.key} className="block space-y-1 text-xs">
                          <div className="flex items-center gap-1.5">
                            <span className="font-mono font-medium">{prop.key}</span>
                            <span className="text-[10px] font-mono opacity-55">({prop.type})</span>
                            {prop.required && <span className="text-rose-400 text-[10px]">*required</span>}
                          </div>
                          {prop.type === "boolean" ? (
                            <select
                              value={toolFormValues[prop.key] ?? ""}
                              onChange={(e) =>
                                setToolFormValues((p) => ({ ...p, [prop.key]: e.target.value }))
                              }
                              className="w-full rounded-lg border px-2.5 py-1.5 outline-none"
                              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                            >
                              <option value="">(default)</option>
                              <option value="true">true</option>
                              <option value="false">false</option>
                            </select>
                          ) : (
                            <input
                              value={toolFormValues[prop.key] ?? ""}
                              onChange={(e) =>
                                setToolFormValues((p) => ({ ...p, [prop.key]: e.target.value }))
                              }
                              placeholder={prop.description || `Enter ${prop.key}`}
                              className="w-full rounded-lg border px-2.5 py-1.5 font-mono text-xs outline-none"
                              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                            />
                          )}
                        </label>
                      ))
                    )}
                  </div>
                )}

                <button
                  disabled={execLoading}
                  onClick={() => void handleExecuteTool()}
                  className="self-start flex items-center gap-1.5 px-4 py-2 rounded-xl text-xs font-semibold text-white cursor-pointer disabled:opacity-50"
                  style={{ backgroundColor: "var(--accent)" }}
                >
                  <Play className="w-3.5 h-3.5" />
                  {execLoading ? "Executing..." : "Execute Tool"}
                </button>
              </>
            ) : (
              <div className="text-xs" style={{ color: "var(--text-muted)" }}>
                Select a tool, resource, or prompt on the left to inspect its output.
              </div>
            )}

            <div className="flex-1 min-h-0 flex flex-col">
              <div className="text-[10.5px] font-semibold uppercase tracking-wider mb-1.5" style={{ color: "var(--text-muted)" }}>
                Execution Output
              </div>
              <pre
                className="flex-1 overflow-auto rounded-xl border p-3 font-mono text-[11px] leading-relaxed selectable"
                style={{
                  backgroundColor: "var(--code-bg)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-secondary)",
                }}
              >
                {execResult ?? "// Run any tool, resource, or prompt to inspect live JSON output."}
              </pre>
            </div>
          </div>
        </div>
      )}

      {/* TAB 2.5: ONE-CLICK MCP WORKFLOWS / MACROS */}
      {tab === "macros" && (
        <div className="flex-1 overflow-y-auto space-y-4 pr-1">
          <div className="flex items-center justify-between">
            <div className="text-xs" style={{ color: "var(--text-muted)" }}>
              Chain built-in Pulse tools &amp; external MCP tools into one-click workflows, hotkeys, or daily schedules.
            </div>
            <button
              onClick={() => setCreatingMacro(!creatingMacro)}
              className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl text-xs font-semibold text-white cursor-pointer"
              style={{ backgroundColor: "var(--accent)" }}
            >
              <Plus className="w-3.5 h-3.5" /> New Macro
            </button>
          </div>

          <AnimatePresence initial={false}>
            {creatingMacro && (
              <motion.div
                key="create-macro-card"
                initial={{ opacity: 0, y: -6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -6 }}
                transition={springs.layout}
                className="rounded-2xl border p-4 space-y-3 text-xs"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--accent-border)" }}
              >
              <div className="grid grid-cols-1 md:grid-cols-3 gap-2.5">
                <input
                  value={macroName}
                  onChange={(e) => setMacroName(e.target.value)}
                  placeholder="Macro name (e.g., Afternoon Triage)"
                  className="rounded-xl border px-3 py-2 outline-none"
                  style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                />
                <input
                  value={macroDesc}
                  onChange={(e) => setMacroDesc(e.target.value)}
                  placeholder="Short description..."
                  className="rounded-xl border px-3 py-2 outline-none"
                  style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                />
                <input
                  value={macroSchedule}
                  onChange={(e) => setMacroSchedule(e.target.value)}
                  placeholder="Optional schedule HH:MM (e.g. 09:00)"
                  className="rounded-xl border px-3 py-2 font-mono outline-none"
                  style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                />
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <select
                  value={macroToolName}
                  onChange={(e) => setMacroToolName(e.target.value)}
                  className="rounded-xl border px-2.5 py-1.5 font-mono outline-none"
                  style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                >
                  <option value="pulse_list_tasks">Pulse: pulse_list_tasks</option>
                  <option value="pulse_get_analytics">Pulse: pulse_get_analytics</option>
                  <option value="pulse_list_goals">Pulse: pulse_list_goals</option>
                  <option value="pulse_list_storyboards">Pulse: pulse_list_storyboards</option>
                  <option value="pulse_list_clipboard">Pulse: pulse_list_clipboard</option>
                  <option value="pulse_list_drafts">Pulse: pulse_list_drafts</option>
                  {mcpTools.map((t) => (
                    <option key={`${t.server_id}::${t.name}`} value={`${t.server_id}::${t.name}`}>
                      {t.server_name}: {t.name}
                    </option>
                  ))}
                </select>
                <input
                  value={macroToolArgs}
                  onChange={(e) => setMacroToolArgs(e.target.value)}
                  placeholder='{"horizon":"today"}'
                  className="flex-1 min-w-[160px] rounded-xl border px-3 py-1.5 font-mono outline-none"
                  style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                />
                <button
                  onClick={() => {
                    try {
                      const args = JSON.parse(macroToolArgs || "{}");
                      const [srv, tool] = macroToolName.includes("::")
                        ? macroToolName.split("::")
                        : ["pulse-builtin", macroToolName];
                      setMacroStepsDraft((p) => [...p, { server_id: srv, tool_name: tool, arguments: args }]);
                    } catch {
                      pushToast("Invalid JSON arguments", "error");
                    }
                  }}
                  className="px-3 py-1.5 rounded-xl border font-medium cursor-pointer hover:bg-white/10"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  + Add Step
                </button>
              </div>

              {macroStepsDraft.length > 0 && (
                <div className="space-y-1 font-mono text-[11px]">
                  {macroStepsDraft.map((st, idx) => (
                    <div key={idx} className="px-2.5 py-1 rounded-lg bg-white/5 flex items-center justify-between">
                      <span>
                        {idx + 1}. [{st.server_id}] {st.tool_name}({JSON.stringify(st.arguments)})
                      </span>
                      <button
                        onClick={() => setMacroStepsDraft((p) => p.filter((_, i) => i !== idx))}
                        className="text-rose-400 cursor-pointer"
                      >
                        ×
                      </button>
                    </div>
                  ))}
                </div>
              )}

              <div className="flex justify-end gap-2">
                <button onClick={() => setCreatingMacro(false)} className="px-3 py-1.5 opacity-60 cursor-pointer">
                  Cancel
                </button>
                <button
                  onClick={async () => {
                    if (!macroName.trim() || macroStepsDraft.length === 0) {
                      pushToast("Add a name and at least 1 step", "warning");
                      return;
                    }
                    await api.upsertMcpMacro({
                      name: macroName.trim(),
                      description: macroDesc,
                      schedule_hhmm: macroSchedule.trim() || null,
                      steps: macroStepsDraft,
                    });
                    await refreshMcp();
                    setMacroName("");
                    setMacroDesc("");
                    setMacroStepsDraft([]);
                    setCreatingMacro(false);
                    pushToast("Saved MCP workflow macro!", "success");
                  }}
                  className="px-4 py-1.5 rounded-xl text-white font-semibold cursor-pointer"
                  style={{ backgroundColor: "var(--accent)" }}
                >
                  Save Macro
                </button>
              </div>
              </motion.div>
            )}
          </AnimatePresence>

          <div className="grid grid-cols-1 lg:grid-cols-2 gap-3">
            {mcpMacros.map((m) => (
              <div
                key={m.id}
                className="rounded-2xl border p-4 space-y-3 surface-card"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              >
                <div className="flex items-start justify-between gap-2">
                  <div>
                    <div className="flex items-center gap-2">
                      <span className="text-sm font-semibold">{m.name}</span>
                      {m.schedule_hhmm && (
                        <span className="font-mono text-[10px] px-1.5 py-0.5 rounded bg-cyan-500/20 text-cyan-300">
                          Daily {m.schedule_hhmm}
                        </span>
                      )}
                      {m.hotkey && (
                        <kbd className="font-mono text-[10px] px-1.5 py-0.5 rounded bg-white/10">
                          {m.hotkey}
                        </kbd>
                      )}
                    </div>
                    <p className="text-xs mt-0.5" style={{ color: "var(--text-muted)" }}>
                      {m.description}
                    </p>
                  </div>
                  <div className="flex items-center gap-1 shrink-0">
                    <button
                      disabled={runningMacroId === m.id}
                      onClick={async () => {
                        setRunningMacroId(m.id);
                        try {
                          const res = await api.runMcpMacro(m.id);
                          setMacroOutput(res);
                          await refreshMcp();
                          pushToast(`Ran "${res.macro_name}" (${res.outputs.length} steps)`, "success");
                        } catch (err) {
                          pushToast(String(err), "error");
                        } finally {
                          setRunningMacroId(null);
                        }
                      }}
                      className="flex items-center gap-1 px-3 py-1.5 rounded-xl text-xs font-semibold text-white cursor-pointer disabled:opacity-50"
                      style={{ backgroundColor: "var(--accent)" }}
                    >
                      <Play className="w-3 h-3" />
                      {runningMacroId === m.id ? "Running..." : "Run"}
                    </button>
                    <button
                      onClick={async () => {
                        await api.deleteMcpMacro(m.id);
                        await refreshMcp();
                      }}
                      className="p-1.5 rounded-lg hover:bg-rose-500/15 hover:text-rose-400 cursor-pointer"
                      style={{ color: "var(--text-muted)" }}
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>

                <div className="flex flex-wrap gap-1.5 font-mono text-[10.5px]">
                  {m.steps.map((st, idx) => (
                    <span
                      key={idx}
                      className="px-2 py-0.5 rounded-lg border"
                      style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                    >
                      {idx + 1}. {st.tool_name}
                    </span>
                  ))}
                </div>
              </div>
            ))}
          </div>

          <AnimatePresence>
            {macroOutput && (
              <motion.div
                key="macro-output-card"
                initial={{ opacity: 0, y: 8 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: 8 }}
                transition={springs.layout}
                className="rounded-2xl border p-4 space-y-2"
                style={{ backgroundColor: "var(--code-bg)", borderColor: "var(--accent-border)" }}
              >
                <div className="flex items-center justify-between text-xs font-mono">
                  <span className="text-emerald-400 font-semibold">
                    Macro Output — {macroOutput.macro_name}
                  </span>
                  <span className="opacity-50">{macroOutput.ran_at.slice(11, 19)}</span>
                </div>
                <pre className="text-[11px] font-mono overflow-auto max-h-60 selectable opacity-85">
                  {JSON.stringify(macroOutput.outputs, null, 2)}
                </pre>
              </motion.div>
            )}
          </AnimatePresence>
        </div>
      )}

      {/* TAB 3: BUILT-IN PULSE MCP SERVER */}
      {tab === "builtin" && builtinMcp && (
        <div className="flex-1 overflow-y-auto space-y-4 max-w-4xl">
          <div
            className="rounded-2xl border p-5 space-y-4"
            style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
          >
            <div className="flex items-center justify-between gap-4">
              <div>
                <div className="flex items-center gap-2">
                  <span
                    className="w-2.5 h-2.5 rounded-full"
                    style={{
                      backgroundColor: builtinMcp.running ? "#10B981" : "#F43F5E",
                      boxShadow: builtinMcp.running ? "0 0 10px #10B981" : undefined,
                    }}
                  />
                  <h2 className="text-base font-semibold">Built-in Pulse Productivity MCP Server</h2>
                </div>
                <p className="text-xs mt-1" style={{ color: "var(--text-muted)" }}>
                  External AI agents (Antigravity, Claude Desktop, Cursor) can read, create, prioritize, and complete your tasks over Streamable HTTP or direct `--mcp-stdio`.
                </p>
              </div>
              <button
                onClick={async () => {
                  await api.toggleBuiltinMcpServer(!builtinMcp.running, builtinMcp.port);
                  await refreshMcp();
                  pushToast(
                    builtinMcp.running ? "Stopped built-in MCP HTTP server" : "Started built-in MCP HTTP server",
                    "info"
                  );
                }}
                className="px-4 py-2 rounded-xl text-xs font-semibold text-white cursor-pointer shrink-0"
                style={{ backgroundColor: builtinMcp.running ? "#EF4444" : "#10B981" }}
              >
                {builtinMcp.running ? "Stop Server" : "Start Server"}
              </button>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3 text-xs font-mono">
              <div className="p-3 rounded-xl border" style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}>
                <div className="text-[10px] uppercase opacity-60">Streamable HTTP</div>
                <div className="mt-1 truncate text-emerald-400">{builtinMcp.http_endpoint}</div>
              </div>
              <div className="p-3 rounded-xl border" style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}>
                <div className="text-[10px] uppercase opacity-60">Exposed Capabilities</div>
                <div className="mt-1">{builtinMcp.exposed_tools} Tools · 3 Resources · 2 Prompts</div>
              </div>
              <div className="p-3 rounded-xl border" style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}>
                <div className="text-[10px] uppercase opacity-60">Requests Served</div>
                <div className="mt-1">{builtinMcp.requests_served}</div>
              </div>
            </div>
          </div>

          {/* Copyable Client Config Snippets */}
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <div className="rounded-2xl border p-4 space-y-2" style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}>
              <div className="flex items-center justify-between">
                <span className="text-xs font-semibold">Option A: Streamable HTTP Config</span>
                <button
                  onClick={() => copyText("http", httpSnippet)}
                  className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[11px] cursor-pointer hover:bg-white/5"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  {copiedSnippet === "http" ? <Check className="w-3 h-3 text-emerald-400" /> : <Copy className="w-3 h-3" />}
                  Copy
                </button>
              </div>
              <pre className="p-3 rounded-xl font-mono text-[11px] overflow-x-auto selectable" style={{ backgroundColor: "var(--code-bg)", color: "var(--text-secondary)" }}>
                {httpSnippet}
              </pre>
            </div>

            <div className="rounded-2xl border p-4 space-y-2" style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}>
              <div className="flex items-center justify-between">
                <span className="text-xs font-semibold">Option B: Direct Stdio Config</span>
                <button
                  onClick={() => copyText("stdio", stdioSnippet)}
                  className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[11px] cursor-pointer hover:bg-white/5"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  {copiedSnippet === "stdio" ? <Check className="w-3 h-3 text-emerald-400" /> : <Copy className="w-3 h-3" />}
                  Copy
                </button>
              </div>
              <pre className="p-3 rounded-xl font-mono text-[11px] overflow-x-auto selectable" style={{ backgroundColor: "var(--code-bg)", color: "var(--text-secondary)" }}>
                {stdioSnippet}
              </pre>
            </div>
          </div>
        </div>
      )}

      {/* TAB 4: LIVE JSON-RPC DEVELOPER LOG DRAWER */}
      {tab === "logs" && (
        <div
          className="flex-1 rounded-2xl border flex flex-col min-h-0 overflow-hidden"
          style={{ backgroundColor: "var(--code-bg)", borderColor: "var(--border-subtle)" }}
        >
          <div
            className="px-4 py-2.5 border-b flex items-center justify-between"
            style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
          >
            <span className="text-xs font-mono font-semibold">Live JSON-RPC 2.0 Wire Traffic</span>
            <button
              onClick={async () => {
                await api.clearMcpLogs();
                await refreshMcp();
              }}
              className="text-xs px-2.5 py-1 rounded-lg border cursor-pointer hover:bg-white/5"
              style={{ borderColor: "var(--border-subtle)", color: "var(--text-muted)" }}
            >
              Clear Logs
            </button>
          </div>
          <div className="flex-1 overflow-y-auto p-3 space-y-2 font-mono text-[11px]">
            {mcpLogs.length === 0 ? (
              <div className="text-center py-12 opacity-50">No JSON-RPC frames captured yet.</div>
            ) : (
              [...mcpLogs].reverse().map((log) => (
                <div
                  key={log.id}
                  className="p-2.5 rounded-xl border space-y-1"
                  style={{
                    backgroundColor: "var(--bg-surface)",
                    borderColor: log.is_error ? "rgba(244,63,94,0.4)" : "var(--border-subtle)",
                  }}
                >
                  <div className="flex items-center gap-2 text-[10.5px]">
                    <span className="opacity-50">{log.timestamp.slice(11, 19)}</span>
                    <span
                      className="px-1.5 py-0.2 rounded uppercase font-semibold"
                      style={{
                        backgroundColor:
                          log.direction === "outbound"
                            ? "rgba(99,102,241,0.2)"
                            : log.direction === "inbound"
                              ? "rgba(16,185,129,0.2)"
                              : "rgba(245,158,11,0.2)",
                        color:
                          log.direction === "outbound"
                            ? "#818CF8"
                            : log.direction === "inbound"
                              ? "#34D399"
                              : "#FBBF24",
                      }}
                    >
                      {log.direction === "outbound" ? "→ OUT" : log.direction === "inbound" ? "← IN" : "SYS"}
                    </span>
                    <span className="font-semibold text-white/90">{log.server_name}</span>
                    <span style={{ color: "var(--accent-hover)" }}>{log.method}</span>
                    {log.duration_ms !== null && (
                      <span className="ml-auto opacity-60">{log.duration_ms}ms</span>
                    )}
                  </div>
                  <pre className="text-[10.5px] opacity-75 overflow-x-auto max-h-28 selectable">
                    {JSON.stringify(log.payload, null, 2)}
                  </pre>
                </div>
              ))
            )}
          </div>
        </div>
      )}
    </div>
  );
};
