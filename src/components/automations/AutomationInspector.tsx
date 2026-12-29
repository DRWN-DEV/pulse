import React, { useEffect, useState } from "react";
import {
  Check,
  Copy,
  KeyRound,
  Sparkles,
  Trash2,
  Webhook,
  Zap,
} from "lucide-react";
import { api } from "../../lib/tauri";
import type {
  Automation,
  AutomationNode,
  AutomationTriggerType,
  McpServerConfig,
  McpToolInfo,
  SocialAccount,
  Storyboard,
} from "../../types";
import {
  BUILTIN_PULSE_TOOLS,
  LANE_META,
  PULSE_EVENT_OPTIONS,
  TRIGGER_CATALOG,
  getNodeLane,
  getNodeMeta,
  getTriggerMeta,
} from "./automationCatalog";

interface AutomationInspectorProps {
  automation: Automation;
  selectedId: string; // "__trigger__" | node.id
  webhookBaseUrl: string;
  storyboards: Storyboard[];
  socialAccounts: SocialAccount[];
  mcpServers: McpServerConfig[];
  mcpTools: McpToolInfo[];
  onChangeTrigger: (nextTrigger: Record<string, unknown>) => void;
  onChangeNode: (nodeId: string, patch: Partial<AutomationNode>) => void;
  onDeleteNode: (nodeId: string) => void;
  onToast: (msg: string, tone?: "info" | "success" | "warning" | "error") => void;
}

const inputCls =
  "w-full px-2.5 py-1.5 rounded-lg border text-xs outline-none transition-colors focus:border-[var(--accent)]";
const inputStyle: React.CSSProperties = {
  backgroundColor: "var(--bg-canvas)",
  borderColor: "var(--border-subtle)",
  color: "var(--text-primary)",
};

export const AutomationInspector: React.FC<AutomationInspectorProps> = ({
  automation,
  selectedId,
  webhookBaseUrl,
  storyboards,
  socialAccounts,
  mcpServers,
  mcpTools,
  onChangeTrigger,
  onChangeNode,
  onDeleteNode,
  onToast,
}) => {
  const [copiedVar, setCopiedVar] = useState<string | null>(null);
  const [rawJsonDraft, setRawJsonDraft] = useState("");
  const [jsonError, setJsonError] = useState<string | null>(null);

  const selectedNode =
    selectedId === "__trigger__"
      ? null
      : automation.nodes.find((n) => n.id === selectedId) ?? null;

  useEffect(() => {
    if (selectedNode && (selectedNode.node_type === "pulse_tool" || selectedNode.node_type === "mcp_tool")) {
      setRawJsonDraft(JSON.stringify(selectedNode.config.arguments ?? {}, null, 2));
      setJsonError(null);
    } else if (selectedNode && selectedNode.node_type === "http_request") {
      setRawJsonDraft(JSON.stringify(selectedNode.config.body ?? {}, null, 2));
      setJsonError(null);
    } else if (selectedNode && selectedNode.node_type === "local_ai_prompt") {
      setRawJsonDraft(
        selectedNode.config.json_schema
          ? JSON.stringify(selectedNode.config.json_schema, null, 2)
          : ""
      );
      setJsonError(null);
    }
  }, [selectedNode?.id, selectedNode?.node_type]);

  const copyToken = (val: string, label?: string) => {
    void api.copyTextToClipboard(val);
    setCopiedVar(val);
    onToast(label ? `Copied ${label}` : `Copied ${val}`, "success");
    window.setTimeout(() => setCopiedVar((c) => (c === val ? null : c)), 1400);
  };

  const triggerType = String(automation.trigger?.type ?? "manual") as AutomationTriggerType;
  const triggerMeta = getTriggerMeta(triggerType);

  const availableVars = [
    ...triggerMeta.sampleVars,
    ...automation.nodes
      .filter((n) => n.id !== selectedNode?.id)
      .map((n) => `{{steps.${n.id}.output}}`),
    "{{now.date}}",
    "{{now.time}}",
  ];

  // TRIGGER INSPECTOR
  if (selectedId === "__trigger__" || !selectedNode) {
    const trig = automation.trigger ?? { type: "manual" };
    const webhookUrl = `${webhookBaseUrl}/${automation.id}`;
    const secret = String(trig.secret ?? "");
    const curlCmd = `curl -X POST "${webhookUrl}" -H "Content-Type: application/json" -H "X-Pulse-Webhook-Token: ${secret}" -d "{\\"title\\":\\"Review Q1 metrics\\",\\"notes\\":\\"Triggered externally\\"}"`;

    return (
      <div className="h-full flex flex-col overflow-hidden">
        <div
          className="px-3.5 py-2.5 border-b flex items-center justify-between shrink-0"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          <div className="flex items-center gap-2">
            <Zap className="w-4 h-4" style={{ color: triggerMeta.color }} />
            <span className="text-xs font-semibold">Trigger Configuration</span>
          </div>
          <span
            className="text-[10px] font-mono px-1.5 py-0.5 rounded"
            style={{ backgroundColor: `${triggerMeta.color}20`, color: triggerMeta.color }}
          >
            {triggerMeta.shortLabel}
          </span>
        </div>

        <div className="flex-1 overflow-y-auto p-3.5 space-y-4">
          {/* Trigger Type Picker */}
          <div className="space-y-1.5">
            <label className="text-[10.5px] font-semibold uppercase tracking-wider opacity-60">
              Trigger Type
            </label>
            <div className="grid grid-cols-1 gap-1.5">
              {TRIGGER_CATALOG.map((item) => {
                const active = triggerType === item.type;
                return (
                  <button
                    key={item.type}
                    onClick={() => onChangeTrigger({ ...item.defaultConfig })}
                    className="text-left px-2.5 py-2 rounded-xl border transition-all cursor-pointer"
                    style={{
                      backgroundColor: active ? `${item.color}18` : "var(--bg-canvas)",
                      borderColor: active ? item.color : "var(--border-subtle)",
                    }}
                  >
                    <div className="flex items-center justify-between">
                      <span className="text-xs font-semibold">{item.label}</span>
                      <span
                        className="w-2 h-2 rounded-full"
                        style={{ backgroundColor: item.color }}
                      />
                    </div>
                    <p className="text-[10.5px] opacity-60 mt-0.5 leading-snug">
                      {item.description}
                    </p>
                  </button>
                );
              })}
            </div>
          </div>

          {/* Dynamic Trigger Settings */}
          <div
            className="p-3 rounded-xl border space-y-3"
            style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
          >
            {triggerType === "schedule" && (
              <>
                <div className="space-y-1">
                  <label className="text-[10.5px] font-medium opacity-70">Schedule Mode</label>
                  <select
                    value={String(trig.mode ?? "cron")}
                    onChange={(e) => onChangeTrigger({ ...trig, mode: e.target.value })}
                    className={inputCls}
                    style={inputStyle}
                  >
                    <option value="cron">5-Field Cron Expression</option>
                    <option value="interval">Every N Minutes (Interval)</option>
                    <option value="daily">Daily at Time (HH:MM)</option>
                    <option value="weekly">Weekly on Day &amp; Time</option>
                  </select>
                </div>

                {String(trig.mode ?? "cron") === "cron" && (
                  <div className="space-y-1.5">
                    <label className="text-[10.5px] font-medium opacity-70">
                      Cron (`min hour dom month dow`)
                    </label>
                    <input
                      value={String(trig.cron ?? "30 8 * * *")}
                      onChange={(e) => onChangeTrigger({ ...trig, cron: e.target.value })}
                      className={`${inputCls} font-mono`}
                      style={inputStyle}
                      placeholder="30 8 * * *"
                    />
                    <div className="flex flex-wrap gap-1">
                      {[
                        { label: "Every 15m", cron: "*/15 * * * *" },
                        { label: "Daily 08:30", cron: "30 8 * * *" },
                        { label: "Weekdays 09:00", cron: "0 9 * * 1-5" },
                        { label: "Sun 19:00", cron: "0 19 * * 0" },
                      ].map((p) => (
                        <button
                          key={p.cron}
                          onClick={() => onChangeTrigger({ ...trig, cron: p.cron })}
                          className="px-1.5 py-0.5 rounded border text-[10px] font-mono hover:bg-white/10 cursor-pointer"
                          style={{ borderColor: "var(--border-subtle)" }}
                        >
                          {p.label}
                        </button>
                      ))}
                    </div>
                  </div>
                )}

                {String(trig.mode) === "interval" && (
                  <div className="space-y-1">
                    <label className="text-[10.5px] font-medium opacity-70">Interval (Minutes)</label>
                    <input
                      type="number"
                      min={1}
                      max={1440}
                      value={Number(trig.interval_mins ?? 60)}
                      onChange={(e) =>
                        onChangeTrigger({ ...trig, interval_mins: Math.max(1, Number(e.target.value) || 1) })
                      }
                      className={`${inputCls} font-mono`}
                      style={inputStyle}
                    />
                  </div>
                )}

                {(String(trig.mode) === "daily" || String(trig.mode) === "weekly") && (
                  <div className="space-y-2">
                    {String(trig.mode) === "weekly" && (
                      <div className="space-y-1">
                        <label className="text-[10.5px] font-medium opacity-70">Day of Week</label>
                        <select
                          value={Number(trig.weekday ?? 1)}
                          onChange={(e) => onChangeTrigger({ ...trig, weekday: Number(e.target.value) })}
                          className={inputCls}
                          style={inputStyle}
                        >
                          {["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"].map(
                            (d, idx) => (
                              <option key={d} value={idx}>
                                {d}
                              </option>
                            )
                          )}
                        </select>
                      </div>
                    )}
                    <div className="space-y-1">
                      <label className="text-[10.5px] font-medium opacity-70">Local Time (24h HH:MM)</label>
                      <input
                        value={String(trig.daily_hhmm ?? "09:00")}
                        onChange={(e) => onChangeTrigger({ ...trig, daily_hhmm: e.target.value })}
                        className={`${inputCls} font-mono`}
                        style={inputStyle}
                        placeholder="09:00"
                      />
                    </div>
                  </div>
                )}
              </>
            )}

            {triggerType === "pulse_event" && (
              <>
                <div className="space-y-1">
                  <label className="text-[10.5px] font-medium opacity-70">Pulse App Event</label>
                  <select
                    value={String(trig.event ?? "task_created")}
                    onChange={(e) => onChangeTrigger({ ...trig, event: e.target.value })}
                    className={inputCls}
                    style={inputStyle}
                  >
                    {PULSE_EVENT_OPTIONS.map((ev) => (
                      <option key={ev.id} value={ev.id}>
                        {ev.label}
                      </option>
                    ))}
                  </select>
                </div>
                <div className="space-y-1">
                  <label className="text-[10.5px] font-medium opacity-70">
                    Optional Tag Filter (for Task Events)
                  </label>
                  <input
                    value={String(trig.tag_filter ?? "")}
                    onChange={(e) => onChangeTrigger({ ...trig, tag_filter: e.target.value })}
                    className={inputCls}
                    style={inputStyle}
                    placeholder="e.g. content (leave blank for all)"
                  />
                </div>
              </>
            )}

            {triggerType === "folder_watch" && (
              <>
                <div className="space-y-1">
                  <label className="text-[10.5px] font-medium opacity-70">Directory Path</label>
                  <input
                    value={String(trig.path ?? "~/Downloads")}
                    onChange={(e) => onChangeTrigger({ ...trig, path: e.target.value })}
                    className={`${inputCls} font-mono`}
                    style={inputStyle}
                    placeholder="C:\Users\...\Videos or ~/Downloads"
                  />
                </div>
                <div className="space-y-1">
                  <label className="text-[10.5px] font-medium opacity-70">
                    Allowed Extensions (comma-separated)
                  </label>
                  <input
                    value={String(trig.extensions ?? "mp4,png,jpg,wav,md")}
                    onChange={(e) => onChangeTrigger({ ...trig, extensions: e.target.value })}
                    className={`${inputCls} font-mono`}
                    style={inputStyle}
                    placeholder="mp4,png,wav,md"
                  />
                </div>
                <label className="flex items-center gap-2 text-xs cursor-pointer">
                  <input
                    type="checkbox"
                    checked={Boolean(trig.recursive)}
                    onChange={(e) => onChangeTrigger({ ...trig, recursive: e.target.checked })}
                  />
                  Watch nested subdirectories recursively
                </label>
              </>
            )}

            {triggerType === "clipboard_pattern" && (
              <>
                <div className="space-y-1">
                  <label className="text-[10.5px] font-medium opacity-70">Media Kind</label>
                  <select
                    value={String(trig.media_kind ?? "any")}
                    onChange={(e) => onChangeTrigger({ ...trig, media_kind: e.target.value })}
                    className={inputCls}
                    style={inputStyle}
                  >
                    <option value="any">Text / Links / Images</option>
                    <option value="text">Text &amp; URLs Only</option>
                    <option value="image">Copied Screenshots / Images Only</option>
                  </select>
                </div>
                <div className="space-y-1">
                  <label className="text-[10.5px] font-medium opacity-70">Regex Pattern</label>
                  <input
                    value={String(trig.pattern ?? "")}
                    onChange={(e) => onChangeTrigger({ ...trig, pattern: e.target.value })}
                    className={`${inputCls} font-mono`}
                    style={inputStyle}
                    placeholder="https?://(tiktok|instagram|x|youtube)\.com/..."
                  />
                  <div className="flex flex-wrap gap-1 pt-1">
                    {[
                      {
                        label: "Social URLs",
                        pattern:
                          "https?://(www\\.)?(tiktok\\.com|instagram\\.com|x\\.com|twitter\\.com|youtube\\.com|youtu\\.be)/\\S+",
                      },
                      { label: "Any URL", pattern: "https?://\\S+" },
                      { label: "Hex Color", pattern: "^#([0-9a-fA-F]{6}|[0-9a-fA-F]{3})$" },
                    ].map((p) => (
                      <button
                        key={p.label}
                        onClick={() => onChangeTrigger({ ...trig, pattern: p.pattern })}
                        className="px-1.5 py-0.5 rounded border text-[10px] font-mono hover:bg-white/10 cursor-pointer"
                        style={{ borderColor: "var(--border-subtle)" }}
                      >
                        {p.label}
                      </button>
                    ))}
                  </div>
                </div>
              </>
            )}

            {triggerType === "manual" && (
              <div className="space-y-1.5">
                <label className="text-[10.5px] font-medium opacity-70">
                  Optional OS Global Hotkey (leave empty for Ctrl+K / Float Bar only)
                </label>
                <input
                  value={String(trig.hotkey ?? "")}
                  onChange={(e) => onChangeTrigger({ ...trig, hotkey: e.target.value })}
                  className={`${inputCls} font-mono`}
                  style={inputStyle}
                  placeholder="e.g. Ctrl+Alt+1 or Ctrl+Shift+M"
                />
                <p className="text-[10.5px] opacity-55">
                  Automatically appears in Ctrl+K Command Palette and Float Bar (Ctrl+Shift+Space).
                </p>
              </div>
            )}

            {triggerType === "webhook" && (
              <div className="space-y-2.5">
                <div className="space-y-1">
                  <label className="text-[10.5px] font-medium opacity-70 flex items-center gap-1">
                    <Webhook className="w-3 h-3 text-amber-400" />
                    Local Webhook POST Endpoint
                  </label>
                  <div className="flex items-center gap-1">
                    <input
                      readOnly
                      value={webhookUrl}
                      className={`${inputCls} font-mono text-[11px]`}
                      style={inputStyle}
                    />
                    <button
                      onClick={() => copyToken(webhookUrl, "Webhook URL")}
                      className="p-1.5 rounded-lg border hover:bg-white/10 cursor-pointer shrink-0"
                      style={{ borderColor: "var(--border-subtle)" }}
                    >
                      <Copy className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>
                <div className="space-y-1">
                  <label className="text-[10.5px] font-medium opacity-70 flex items-center gap-1">
                    <KeyRound className="w-3 h-3 text-amber-400" />
                    Secret Token (`X-Pulse-Webhook-Token`)
                  </label>
                  <div className="flex items-center gap-1">
                    <input
                      value={secret}
                      onChange={(e) => onChangeTrigger({ ...trig, secret: e.target.value })}
                      className={`${inputCls} font-mono text-[11px]`}
                      style={inputStyle}
                    />
                    <button
                      onClick={() =>
                        onChangeTrigger({
                          ...trig,
                          secret: `pls_${Math.random().toString(36).slice(2, 10)}${Math.random().toString(36).slice(2, 10)}`,
                        })
                      }
                      className="px-2 py-1.5 rounded-lg border text-[10.5px] hover:bg-white/10 cursor-pointer shrink-0"
                      style={{ borderColor: "var(--border-subtle)" }}
                    >
                      Rotate
                    </button>
                  </div>
                </div>
                <button
                  onClick={() => copyToken(curlCmd, "cURL test command")}
                  className="w-full py-1.5 rounded-lg border text-[11px] font-mono hover:bg-white/10 cursor-pointer"
                  style={{ borderColor: "var(--border-subtle)", color: "var(--accent-hover)" }}
                >
                  Copy Ready-to-Run cURL Command
                </button>
              </div>
            )}

            {triggerType === "mcp_trigger" && (
              <div className="space-y-1.5 text-[11px] opacity-75 leading-relaxed">
                <p>
                  Exposed automatically via Pulse&apos;s built-in MCP Server and Local GPU AI Studio as{" "}
                  <code className="font-mono text-cyan-400">pulse_run_automation</code>.
                </p>
                <p className="font-mono text-[10.5px] p-2 rounded-lg bg-black/30">
                  {`{ "automation_id": "${automation.id}", "payload": { "input": "..." } }`}
                </p>
              </div>
            )}
          </div>
        </div>
      </div>
    );
  }

  // NODE INSPECTOR
  const meta = getNodeMeta(selectedNode.node_type);
  const lane = getNodeLane(selectedNode.node_type);
  const laneMeta = LANE_META[lane];
  const lockedByStrict = automation.strict_local && lane === "external_cloud";
  const cfg = selectedNode.config ?? {};
  const setCfg = (patch: Record<string, unknown>) =>
    onChangeNode(selectedNode.id, { config: { ...cfg, ...patch } });

  const serverTools = mcpTools.filter(
    (t) => !cfg.server_id || t.server_id === String(cfg.server_id)
  );

  return (
    <div className="h-full flex flex-col overflow-hidden">
      <div
        className="px-3.5 py-2.5 border-b flex items-center justify-between gap-2 shrink-0"
        style={{ borderColor: "var(--border-subtle)" }}
      >
        <div className="min-w-0">
          <div className="flex items-center gap-1.5">
            <span
              className="text-[9px] font-mono font-semibold px-1.5 py-0.5 rounded shrink-0"
              style={{ backgroundColor: laneMeta.bg, color: laneMeta.color }}
            >
              {laneMeta.short}
            </span>
            <span className="text-xs font-semibold truncate">{meta.label}</span>
          </div>
          <span className="font-mono text-[10px] opacity-55">
            {selectedNode.id} · {laneMeta.label}
          </span>
        </div>
        <button
          onClick={() => onDeleteNode(selectedNode.id)}
          className="p-1.5 rounded-lg hover:bg-rose-500/15 hover:text-rose-400 cursor-pointer shrink-0"
          style={{ color: "var(--text-muted)" }}
          title="Delete Step"
        >
          <Trash2 className="w-3.5 h-3.5" />
        </button>
      </div>

      <div className="flex-1 overflow-y-auto p-3.5 space-y-3.5">
        {lockedByStrict && (
          <div
            className="p-2.5 rounded-xl border text-[11px] leading-snug"
            style={{
              backgroundColor: "rgba(244,63,94,0.12)",
              borderColor: "rgba(244,63,94,0.35)",
              color: "#FDA4AF",
            }}
          >
            <strong>Locked by Strict Local / Offline Mode:</strong> This workflow will refuse to run external network or cloud nodes until Strict Local is turned OFF.
          </div>
        )}
        {/* Step Label */}
        <div className="space-y-1">
          <label className="text-[10.5px] font-medium opacity-70">Step Label</label>
          <input
            value={selectedNode.label}
            onChange={(e) => onChangeNode(selectedNode.id, { label: e.target.value })}
            className={inputCls}
            style={inputStyle}
          />
        </div>

        {/* Click-to-Copy Template Variables */}
        <div className="space-y-1">
          <div className="flex items-center gap-1 text-[10px] font-semibold uppercase tracking-wider opacity-60">
            <Sparkles className="w-3 h-3" style={{ color: "var(--accent)" }} />
            Template Variables (Click to Copy)
          </div>
          <div className="flex flex-wrap gap-1">
            {availableVars.slice(0, 10).map((v) => (
              <button
                key={v}
                onClick={() => copyToken(v)}
                className="flex items-center gap-1 px-1.5 py-0.5 rounded border font-mono text-[9.5px] cursor-pointer hover:bg-white/10 transition-colors"
                style={{
                  borderColor: copiedVar === v ? "#10B981" : "var(--border-subtle)",
                  color: copiedVar === v ? "#34D399" : "var(--accent-hover)",
                }}
              >
                {copiedVar === v && <Check className="w-2.5 h-2.5" />}
                {v}
              </button>
            ))}
          </div>
        </div>

        {/* Dynamic Per-Node Configuration Forms */}
        <div
          className="p-3 rounded-xl border space-y-2.5"
          style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
        >
          {selectedNode.node_type === "create_task" && (
            <>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Task Title</label>
                <input
                  value={String(cfg.title ?? "")}
                  onChange={(e) => setCfg({ title: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                  placeholder="Review {{trigger.file_name}}"
                />
              </div>
              <div className="grid grid-cols-2 gap-2">
                <div className="space-y-1">
                  <label className="text-[10.5px] opacity-70">Horizon</label>
                  <select
                    value={String(cfg.horizon ?? "today")}
                    onChange={(e) => setCfg({ horizon: e.target.value })}
                    className={inputCls}
                    style={inputStyle}
                  >
                    <option value="inbox">Inbox</option>
                    <option value="today">Today</option>
                    <option value="week">This Week</option>
                    <option value="month">This Month</option>
                    <option value="backlog">Backlog</option>
                  </select>
                </div>
                <div className="space-y-1">
                  <label className="text-[10.5px] opacity-70">Priority</label>
                  <select
                    value={Number(cfg.priority ?? 2)}
                    onChange={(e) => setCfg({ priority: Number(e.target.value) })}
                    className={inputCls}
                    style={inputStyle}
                  >
                    <option value={0}>None</option>
                    <option value={1}>Low</option>
                    <option value={2}>Medium</option>
                    <option value={3}>High</option>
                  </select>
                </div>
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Tags (comma-separated)</label>
                <input
                  value={Array.isArray(cfg.tags) ? cfg.tags.join(", ") : String(cfg.tags ?? "")}
                  onChange={(e) =>
                    setCfg({
                      tags: e.target.value
                        .split(",")
                        .map((s) => s.trim())
                        .filter(Boolean),
                    })
                  }
                  className={inputCls}
                  style={inputStyle}
                  placeholder="content, automated"
                />
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Notes (Markdown)</label>
                <textarea
                  rows={3}
                  value={String(cfg.notes_md ?? "")}
                  onChange={(e) => setCfg({ notes_md: e.target.value })}
                  className={`${inputCls} resize-y`}
                  style={inputStyle}
                />
              </div>
            </>
          )}

          {selectedNode.node_type === "create_note" && (
            <>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Note Title</label>
                <input
                  value={String(cfg.title ?? "")}
                  onChange={(e) => setCfg({ title: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                />
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Content (Markdown)</label>
                <textarea
                  rows={5}
                  value={String(cfg.content_md ?? "")}
                  onChange={(e) => setCfg({ content_md: e.target.value })}
                  className={`${inputCls} font-mono resize-y`}
                  style={inputStyle}
                />
              </div>
              <label className="flex items-center gap-2 text-xs cursor-pointer">
                <input
                  type="checkbox"
                  checked={Boolean(cfg.pinned)}
                  onChange={(e) => setCfg({ pinned: e.target.checked })}
                />
                Pin note to top of Scratchpad
              </label>
            </>
          )}

          {selectedNode.node_type === "create_caption_draft" && (
            <>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Draft Title</label>
                <input
                  value={String(cfg.title ?? "")}
                  onChange={(e) => setCfg({ title: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                />
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Platform</label>
                <select
                  value={String(cfg.platform ?? "tiktok")}
                  onChange={(e) => setCfg({ platform: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                >
                  {["tiktok", "instagram", "youtube", "x", "threads", "linkedin", "facebook"].map((p) => (
                    <option key={p} value={p}>
                      {p}
                    </option>
                  ))}
                </select>
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Hook</label>
                <input
                  value={String(cfg.hook ?? "")}
                  onChange={(e) => setCfg({ hook: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                />
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Caption Body</label>
                <textarea
                  rows={4}
                  value={String(cfg.caption ?? "")}
                  onChange={(e) => setCfg({ caption: e.target.value })}
                  className={`${inputCls} resize-y`}
                  style={inputStyle}
                />
              </div>
            </>
          )}

          {selectedNode.node_type === "add_storyboard_card" && (
            <>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Target Storyboard</label>
                <select
                  value={String(cfg.board_id ?? "")}
                  onChange={(e) => setCfg({ board_id: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                >
                  <option value="">Default (First Storyboard)</option>
                  {storyboards.map((b) => (
                    <option key={b.id} value={b.id}>
                      {b.name} ({b.aspect_ratio})
                    </option>
                  ))}
                </select>
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Card Type</label>
                <select
                  value={String(cfg.card_type ?? "auto")}
                  onChange={(e) => setCfg({ card_type: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                >
                  <option value="auto">Auto-Detect from Media File</option>
                  <option value="script">Script / Shot Card</option>
                  <option value="image">Image Reference</option>
                  <option value="video">Video Reference</option>
                  <option value="audio">Audio / Voiceover</option>
                  <option value="note">Sticky Note</option>
                </select>
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Card Title</label>
                <input
                  value={String(cfg.title ?? "")}
                  onChange={(e) => setCfg({ title: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                />
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Optional Local File Path (Auto-Ingest)</label>
                <input
                  value={String(cfg.file_path ?? "")}
                  onChange={(e) => setCfg({ file_path: e.target.value })}
                  className={`${inputCls} font-mono`}
                  style={inputStyle}
                  placeholder="{{trigger.file_path}}"
                />
              </div>
            </>
          )}

          {selectedNode.node_type === "pulse_tool" && (
            <>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Pulse Internal Tool (25 Built-In)</label>
                <select
                  value={String(cfg.tool_name ?? "pulse_list_tasks")}
                  onChange={(e) => setCfg({ tool_name: e.target.value })}
                  className={`${inputCls} font-mono`}
                  style={inputStyle}
                >
                  {BUILTIN_PULSE_TOOLS.map((t) => (
                    <option key={t} value={t}>
                      {t}
                    </option>
                  ))}
                </select>
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Arguments JSON</label>
                <textarea
                  rows={5}
                  value={rawJsonDraft}
                  onChange={(e) => {
                    setRawJsonDraft(e.target.value);
                    try {
                      const parsed = JSON.parse(e.target.value || "{}");
                      setCfg({ arguments: parsed });
                      setJsonError(null);
                    } catch (err) {
                      setJsonError(String(err));
                    }
                  }}
                  className={`${inputCls} font-mono resize-y`}
                  style={inputStyle}
                />
                {jsonError && <p className="text-[10px] text-rose-400">{jsonError}</p>}
              </div>
            </>
          )}

          {selectedNode.node_type === "local_ai_prompt" && (
            <>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">
                  Local AI Prompt (Serialized Hardware Queue)
                </label>
                <textarea
                  rows={5}
                  value={String(cfg.prompt ?? "")}
                  onChange={(e) => setCfg({ prompt: e.target.value })}
                  className={`${inputCls} resize-y`}
                  style={inputStyle}
                />
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Tight System Prompt (Optional)</label>
                <input
                  value={String(cfg.system_prompt ?? "")}
                  onChange={(e) => setCfg({ system_prompt: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                  placeholder="Default: concise deterministic 9B automation engine"
                />
              </div>
              <div className="grid grid-cols-2 gap-2">
                <div className="space-y-1">
                  <label className="text-[10.5px] opacity-70">Max Scoped Tools (0–6)</label>
                  <select
                    value={Number(cfg.max_tools ?? 0)}
                    onChange={(e) => setCfg({ max_tools: Number(e.target.value) })}
                    className={`${inputCls} font-mono`}
                    style={inputStyle}
                  >
                    <option value={0}>0 (Fastest · Text/JSON)</option>
                    <option value={3}>3 tools (9B Optimal)</option>
                    <option value={4}>4 tools (Balanced)</option>
                    <option value={5}>5 tools</option>
                    <option value={6}>6 tools (Max 9B Cap)</option>
                  </select>
                </div>
                <div className="flex flex-col justify-end pb-1">
                  <label className="flex items-center gap-1.5 text-[11px] cursor-pointer">
                    <input
                      type="checkbox"
                      checked={Boolean(cfg.thinking_mode)}
                      onChange={(e) => setCfg({ thinking_mode: e.target.checked })}
                    />
                    Thinking ON (OFF default)
                  </label>
                </div>
              </div>
              <label className="flex items-center gap-2 text-[11.5px] cursor-pointer">
                <input
                  type="checkbox"
                  checked={Boolean(cfg.strict_json)}
                  onChange={(e) => setCfg({ strict_json: e.target.checked })}
                />
                Enforce Strict JSON Output (GBNF Grammar)
              </label>
              {Boolean(cfg.strict_json) && (
                <div className="space-y-1">
                  <label className="text-[10px] font-mono opacity-65">
                    Optional JSON Schema (Leave empty for generic JSON object)
                  </label>
                  <textarea
                    rows={4}
                    value={rawJsonDraft}
                    onChange={(e) => {
                      setRawJsonDraft(e.target.value);
                      if (!e.target.value.trim()) {
                        setCfg({ json_schema: null });
                        setJsonError(null);
                        return;
                      }
                      try {
                        setCfg({ json_schema: JSON.parse(e.target.value) });
                        setJsonError(null);
                      } catch (err) {
                        setJsonError(String(err));
                      }
                    }}
                    placeholder='{"type":"object","properties":{"summary":{"type":"string"}},"required":["summary"]}'
                    className={`${inputCls} font-mono text-[10.5px] resize-y`}
                    style={inputStyle}
                  />
                  {jsonError && <p className="text-[10px] text-rose-400">{jsonError}</p>}
                </div>
              )}
              <label className="flex items-center gap-2 text-[11.5px] cursor-pointer">
                <input
                  type="checkbox"
                  checked={cfg.auto_hibernate_social !== false}
                  onChange={(e) => setCfg({ auto_hibernate_social: e.target.checked })}
                />
                Auto-hibernate Social tabs if free VRAM &lt; 900 MB
              </label>
              <label
                className={`flex items-center gap-2 text-[11.5px] ${
                  automation.strict_local ? "opacity-40 cursor-not-allowed" : "cursor-pointer"
                }`}
              >
                <input
                  type="checkbox"
                  disabled={automation.strict_local}
                  checked={!automation.strict_local && Boolean(cfg.cloud_fallback)}
                  onChange={(e) => setCfg({ cloud_fallback: e.target.checked })}
                />
                Explicit Cloud Fallback if Local GPU is offline
              </label>
            </>
          )}

          {selectedNode.node_type === "cloud_ai_prompt" && (
            <>
              <div className="grid grid-cols-2 gap-2">
                <div className="space-y-1">
                  <label className="text-[10.5px] opacity-70">Cloud Provider</label>
                  <select
                    value={String(cfg.provider ?? "auto")}
                    onChange={(e) => setCfg({ provider: e.target.value })}
                    className={inputCls}
                    style={inputStyle}
                  >
                    <option value="auto">Auto (Settings Default)</option>
                    <option value="gemini">Google Gemini</option>
                    <option value="openai">OpenAI</option>
                    <option value="anthropic">Anthropic Claude</option>
                  </select>
                </div>
                <div className="space-y-1">
                  <label className="text-[10.5px] opacity-70">Model Override</label>
                  <input
                    value={String(cfg.model ?? "")}
                    onChange={(e) => setCfg({ model: e.target.value })}
                    className={`${inputCls} font-mono`}
                    style={inputStyle}
                    placeholder="Default model"
                  />
                </div>
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Cloud Prompt</label>
                <textarea
                  rows={5}
                  value={String(cfg.prompt ?? "")}
                  onChange={(e) => setCfg({ prompt: e.target.value })}
                  className={`${inputCls} resize-y`}
                  style={inputStyle}
                />
              </div>
              <div className="grid grid-cols-3 gap-1.5">
                <div className="space-y-1">
                  <label className="text-[10px] opacity-65">Timeout (s)</label>
                  <input
                    type="number"
                    min={5}
                    max={120}
                    value={Number(cfg.timeout_secs ?? 30)}
                    onChange={(e) => setCfg({ timeout_secs: Number(e.target.value) || 30 })}
                    className={`${inputCls} font-mono`}
                    style={inputStyle}
                  />
                </div>
                <div className="space-y-1">
                  <label className="text-[10px] opacity-65">Retries</label>
                  <input
                    type="number"
                    min={0}
                    max={5}
                    value={Number(cfg.max_retries ?? 2)}
                    onChange={(e) => setCfg({ max_retries: Number(e.target.value) || 0 })}
                    className={`${inputCls} font-mono`}
                    style={inputStyle}
                  />
                </div>
                <div className="space-y-1">
                  <label className="text-[10px] opacity-65">Backoff ms</label>
                  <input
                    type="number"
                    min={100}
                    max={5000}
                    value={Number(cfg.backoff_ms ?? 500)}
                    onChange={(e) => setCfg({ backoff_ms: Number(e.target.value) || 400 })}
                    className={`${inputCls} font-mono`}
                    style={inputStyle}
                  />
                </div>
              </div>
            </>
          )}

          {selectedNode.node_type === "local_shell" && (
            <>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Local PowerShell / OS Command</label>
                <textarea
                  rows={4}
                  value={String(cfg.command ?? "")}
                  onChange={(e) => setCfg({ command: e.target.value })}
                  className={`${inputCls} font-mono resize-y`}
                  style={inputStyle}
                  placeholder="Get-Date -Format 'yyyy-MM-dd HH:mm'"
                />
              </div>
              <div className="grid grid-cols-3 gap-2">
                <div className="col-span-2 space-y-1">
                  <label className="text-[10.5px] opacity-70">Working Directory (Optional)</label>
                  <input
                    value={String(cfg.working_dir ?? "")}
                    onChange={(e) => setCfg({ working_dir: e.target.value })}
                    className={`${inputCls} font-mono`}
                    style={inputStyle}
                    placeholder="~/Downloads"
                  />
                </div>
                <div className="space-y-1">
                  <label className="text-[10.5px] opacity-70">Timeout (s)</label>
                  <input
                    type="number"
                    min={2}
                    max={60}
                    value={Number(cfg.timeout_secs ?? 15)}
                    onChange={(e) => setCfg({ timeout_secs: Number(e.target.value) || 15 })}
                    className={`${inputCls} font-mono`}
                    style={inputStyle}
                  />
                </div>
              </div>
            </>
          )}

          {selectedNode.node_type === "mcp_tool" && (
            <>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Connected MCP Server</label>
                <select
                  value={String(cfg.server_id ?? "")}
                  onChange={(e) => setCfg({ server_id: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                >
                  <option value="">Select MCP Server...</option>
                  {mcpServers.map((s) => (
                    <option key={s.id} value={s.id}>
                      {s.name} ({s.status})
                    </option>
                  ))}
                </select>
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">MCP Tool Name</label>
                {serverTools.length > 0 ? (
                  <select
                    value={String(cfg.tool_name ?? "")}
                    onChange={(e) => setCfg({ tool_name: e.target.value })}
                    className={`${inputCls} font-mono`}
                    style={inputStyle}
                  >
                    <option value="">Select tool...</option>
                    {serverTools.map((t) => (
                      <option key={`${t.server_id}-${t.name}`} value={t.name}>
                        {t.name} ({t.server_name})
                      </option>
                    ))}
                  </select>
                ) : (
                  <input
                    value={String(cfg.tool_name ?? "")}
                    onChange={(e) => setCfg({ tool_name: e.target.value })}
                    className={`${inputCls} font-mono`}
                    style={inputStyle}
                    placeholder="tool_name (connect server in MCP Hub)"
                  />
                )}
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Arguments JSON</label>
                <textarea
                  rows={5}
                  value={rawJsonDraft}
                  onChange={(e) => {
                    setRawJsonDraft(e.target.value);
                    try {
                      const parsed = JSON.parse(e.target.value || "{}");
                      setCfg({ arguments: parsed });
                      setJsonError(null);
                    } catch (err) {
                      setJsonError(String(err));
                    }
                  }}
                  className={`${inputCls} font-mono resize-y`}
                  style={inputStyle}
                />
                {jsonError && <p className="text-[10px] text-rose-400">{jsonError}</p>}
              </div>
              <div className="grid grid-cols-3 gap-1.5 pt-1">
                <div className="space-y-1">
                  <label className="text-[10px] opacity-65">Timeout (s)</label>
                  <input
                    type="number"
                    min={2}
                    max={120}
                    value={Number(cfg.timeout_secs ?? 20)}
                    onChange={(e) => setCfg({ timeout_secs: Number(e.target.value) || 20 })}
                    className={`${inputCls} font-mono`}
                    style={inputStyle}
                  />
                </div>
                <div className="space-y-1">
                  <label className="text-[10px] opacity-65">Retries</label>
                  <input
                    type="number"
                    min={0}
                    max={5}
                    value={Number(cfg.max_retries ?? 2)}
                    onChange={(e) => setCfg({ max_retries: Number(e.target.value) || 0 })}
                    className={`${inputCls} font-mono`}
                    style={inputStyle}
                  />
                </div>
                <div className="space-y-1">
                  <label className="text-[10px] opacity-65">Backoff ms</label>
                  <input
                    type="number"
                    min={100}
                    max={5000}
                    value={Number(cfg.backoff_ms ?? 400)}
                    onChange={(e) => setCfg({ backoff_ms: Number(e.target.value) || 400 })}
                    className={`${inputCls} font-mono`}
                    style={inputStyle}
                  />
                </div>
              </div>
            </>
          )}

          {selectedNode.node_type === "focus_shield" && (
            <div className="space-y-1">
              <label className="text-[10.5px] opacity-70">Focus Shield Action</label>
              <select
                value={String(cfg.action ?? "enable")}
                onChange={(e) => setCfg({ action: e.target.value })}
                className={inputCls}
                style={inputStyle}
              >
                <option value="enable">Enable Focus Shield (Lock &amp; Mute)</option>
                <option value="disable">Disable Focus Shield</option>
                <option value="toggle">Toggle Focus Shield</option>
              </select>
            </div>
          )}

          {selectedNode.node_type === "social_action" && (
            <>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Social Action</label>
                <select
                  value={String(cfg.action ?? "sleep_all")}
                  onChange={(e) => setCfg({ action: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                >
                  <option value="sleep_all">Hibernate All Social WebViews (Free RAM)</option>
                  <option value="sleep_account">Hibernate Specific Account</option>
                  <option value="open_account">Open Specific Social Account</option>
                  <option value="enable_feed_blocker">Enable No-Feed Blocker</option>
                  <option value="disable_feed_blocker">Disable No-Feed Blocker</option>
                </select>
              </div>
              {String(cfg.action ?? "sleep_all") !== "sleep_all" && (
                <div className="space-y-1">
                  <label className="text-[10.5px] opacity-70">Social Account</label>
                  <select
                    value={String(cfg.account_id ?? "")}
                    onChange={(e) => setCfg({ account_id: e.target.value })}
                    className={inputCls}
                    style={inputStyle}
                  >
                    <option value="">Select account...</option>
                    {socialAccounts.map((a) => (
                      <option key={a.id} value={a.id}>
                        {a.name} ({a.platform})
                      </option>
                    ))}
                  </select>
                </div>
              )}
            </>
          )}

          {selectedNode.node_type === "switch_workspace" && (
            <>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Target Workspace Section</label>
                <select
                  value={String(cfg.section ?? "today")}
                  onChange={(e) => setCfg({ section: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                >
                  {[
                    "today",
                    "inbox",
                    "week",
                    "month",
                    "goals",
                    "filters",
                    "notes",
                    "analytics",
                    "storyboard",
                    "drafts",
                    "clipboard",
                    "local_ai",
                    "automations",
                    "mcp",
                  ].map((s) => (
                    <option key={s} value={s}>
                      {s}
                    </option>
                  ))}
                </select>
              </div>
            </>
          )}

          {selectedNode.node_type === "notify" && (
            <>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Notification Title</label>
                <input
                  value={String(cfg.title ?? "")}
                  onChange={(e) => setCfg({ title: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                />
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Message Body</label>
                <textarea
                  rows={3}
                  value={String(cfg.body ?? "")}
                  onChange={(e) => setCfg({ body: e.target.value })}
                  className={`${inputCls} resize-y`}
                  style={inputStyle}
                />
              </div>
            </>
          )}

          {selectedNode.node_type === "run_trend_pulse" && (
            <>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">AI Synthesis Engine</label>
                <select
                  value={String(cfg.ai_engine ?? "auto")}
                  onChange={(e) => setCfg({ ai_engine: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                >
                  <option value="auto">Auto (Local GPU → Cloud)</option>
                  <option value="local">Local GPU Only</option>
                  <option value="gemini">Gemini API</option>
                  <option value="anthropic">Claude API</option>
                  <option value="openai">OpenAI API</option>
                  <option value="openrouter">OpenRouter</option>
                </select>
              </div>
              <label className="flex items-center gap-2 text-[11px] cursor-pointer">
                <input
                  type="checkbox"
                  checked={Boolean(cfg.run_ai_synthesis ?? true)}
                  onChange={(e) => setCfg({ run_ai_synthesis: e.target.checked })}
                />
                Synthesize breakout clusters with AI
              </label>
              <label className="flex items-center gap-2 text-[11px] cursor-pointer">
                <input
                  type="checkbox"
                  checked={Boolean(cfg.absorb_darwin ?? true)}
                  onChange={(e) => setCfg({ absorb_darwin: e.target.checked })}
                />
                Auto-absorb breakout trends into DARWIN Brain
              </label>
              <div
                className="p-2 rounded-lg border text-[10px] font-mono space-y-0.5"
                style={{ borderColor: "var(--border-subtle)", backgroundColor: "var(--bg-canvas)", color: "var(--text-muted)" }}
              >
                <div className="text-cyan-400 font-semibold">Downstream Output Variables:</div>
                <div>{`{{steps.${selectedNode.id}.top_topic}}`} · {`{{steps.${selectedNode.id}.breakout_count}}`}</div>
                <div>{`{{steps.${selectedNode.id}.top_trends_digest}}`}</div>
              </div>
            </>
          )}

          {selectedNode.node_type === "darwin_absorb" && (
            <>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Star Title</label>
                <input
                  value={String(cfg.title ?? "")}
                  onChange={(e) => setCfg({ title: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                  placeholder="Trend Digest: {{steps.step_1.top_topic}}"
                />
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Star Content (supports [[Wikilinks]])</label>
                <textarea
                  rows={4}
                  value={String(cfg.content ?? "")}
                  onChange={(e) => setCfg({ content: e.target.value })}
                  className={`${inputCls} font-mono resize-y`}
                  style={inputStyle}
                />
              </div>
              <label className="flex items-center gap-2 text-[11px] cursor-pointer">
                <input
                  type="checkbox"
                  checked={Boolean(cfg.evolve ?? true)}
                  onChange={(e) => setCfg({ evolve: e.target.checked })}
                />
                Run Fast Synaptic Evolution after absorption
              </label>
            </>
          )}

          {selectedNode.node_type === "scrape_url" && (
            <>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Target Website URL</label>
                <input
                  value={String(cfg.url ?? "")}
                  onChange={(e) => setCfg({ url: e.target.value })}
                  className={`${inputCls} font-mono`}
                  style={inputStyle}
                  placeholder="https://news.ycombinator.com or {{trigger.url}}"
                />
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Optional CSS Selector</label>
                <input
                  value={String(cfg.selector ?? "")}
                  onChange={(e) => setCfg({ selector: e.target.value })}
                  className={`${inputCls} font-mono`}
                  style={inputStyle}
                  placeholder="Leave blank for auto-detection, or e.g. article, .card"
                />
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Monitor / Recipe Label</label>
                <input
                  value={String(cfg.recipe_name ?? "")}
                  onChange={(e) => setCfg({ recipe_name: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                  placeholder="Daily Trend Monitor"
                />
              </div>
              <div
                className="p-2 rounded-lg border text-[10px] font-mono space-y-0.5"
                style={{ borderColor: "var(--border-subtle)", backgroundColor: "var(--bg-canvas)", color: "var(--text-muted)" }}
              >
                <div className="text-cyan-400 font-semibold">Downstream Output Variables:</div>
                <div>{`{{steps.${selectedNode.id}.title}}`} · {`{{steps.${selectedNode.id}.items_count}}`}</div>
                <div>{`{{steps.${selectedNode.id}.diff_summary}}`}</div>
                <div>{`{{steps.${selectedNode.id}.top_keywords}}`}</div>
              </div>
            </>
          )}

          {selectedNode.node_type === "http_request" && (
            <>
              <div className="grid grid-cols-3 gap-2">
                <select
                  value={String(cfg.method ?? "GET")}
                  onChange={(e) => setCfg({ method: e.target.value })}
                  className={`${inputCls} font-mono`}
                  style={inputStyle}
                >
                  {["GET", "POST", "PUT", "PATCH", "DELETE"].map((m) => (
                    <option key={m} value={m}>
                      {m}
                    </option>
                  ))}
                </select>
                <input
                  value={String(cfg.url ?? "")}
                  onChange={(e) => setCfg({ url: e.target.value })}
                  className={`${inputCls} col-span-2 font-mono`}
                  style={inputStyle}
                  placeholder="https://..."
                />
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">JSON Body</label>
                <textarea
                  rows={4}
                  value={rawJsonDraft}
                  onChange={(e) => {
                    setRawJsonDraft(e.target.value);
                    try {
                      setCfg({ body: JSON.parse(e.target.value || "{}") });
                      setJsonError(null);
                    } catch {
                      setCfg({ body: e.target.value });
                    }
                  }}
                  className={`${inputCls} font-mono resize-y`}
                  style={inputStyle}
                />
              </div>
              <div className="grid grid-cols-3 gap-1.5">
                <div className="space-y-1">
                  <label className="text-[10px] opacity-65">Timeout (s)</label>
                  <input
                    type="number"
                    min={2}
                    max={120}
                    value={Number(cfg.timeout_secs ?? 15)}
                    onChange={(e) => setCfg({ timeout_secs: Number(e.target.value) || 15 })}
                    className={`${inputCls} font-mono`}
                    style={inputStyle}
                  />
                </div>
                <div className="space-y-1">
                  <label className="text-[10px] opacity-65">Retries</label>
                  <input
                    type="number"
                    min={0}
                    max={5}
                    value={Number(cfg.max_retries ?? 2)}
                    onChange={(e) => setCfg({ max_retries: Number(e.target.value) || 0 })}
                    className={`${inputCls} font-mono`}
                    style={inputStyle}
                  />
                </div>
                <div className="space-y-1">
                  <label className="text-[10px] opacity-65">Backoff ms</label>
                  <input
                    type="number"
                    min={100}
                    max={5000}
                    value={Number(cfg.backoff_ms ?? 400)}
                    onChange={(e) => setCfg({ backoff_ms: Number(e.target.value) || 400 })}
                    className={`${inputCls} font-mono`}
                    style={inputStyle}
                  />
                </div>
              </div>
            </>
          )}

          {selectedNode.node_type === "condition" && (
            <>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Left Value (Supports `{"{{...}}"}`)</label>
                <input
                  value={String(cfg.left ?? "")}
                  onChange={(e) => setCfg({ left: e.target.value })}
                  className={`${inputCls} font-mono`}
                  style={inputStyle}
                />
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Operator</label>
                <select
                  value={String(cfg.operator ?? "contains")}
                  onChange={(e) => setCfg({ operator: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                >
                  <option value="contains">Contains</option>
                  <option value="not_contains">Does Not Contain</option>
                  <option value="equals">Equals</option>
                  <option value="not_equals">Not Equals</option>
                  <option value="regex">Matches Regex</option>
                  <option value="gt">Greater Than (&gt;)</option>
                  <option value="lt">Less Than (&lt;)</option>
                  <option value="is_empty">Is Empty</option>
                  <option value="not_empty">Is Not Empty</option>
                </select>
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Right Value</label>
                <input
                  value={String(cfg.right ?? "")}
                  onChange={(e) => setCfg({ right: e.target.value })}
                  className={`${inputCls} font-mono`}
                  style={inputStyle}
                />
              </div>
            </>
          )}

          {selectedNode.node_type === "delay" && (
            <div className="space-y-1">
              <label className="text-[10.5px] opacity-70">Delay Duration (Seconds, max 300)</label>
              <input
                type="number"
                min={1}
                max={300}
                value={Number(cfg.seconds ?? 5)}
                onChange={(e) => setCfg({ seconds: Math.max(1, Number(e.target.value) || 1) })}
                className={`${inputCls} font-mono`}
                style={inputStyle}
              />
            </div>
          )}

          {selectedNode.node_type === "approval_gate" && (
            <>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Review / Approval Mode</label>
                <select
                  value={String(cfg.review_mode ?? "auto")}
                  onChange={(e) => setCfg({ review_mode: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                >
                  <option value="auto">Auto (Editable Social Taste Editor if posts present)</option>
                  <option value="social_posts">Social Multi-Platform Taste Editor</option>
                  <option value="simple">Simple Confirm / Reject</option>
                </select>
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Prompt Shown to You</label>
                <textarea
                  rows={3}
                  value={String(cfg.prompt ?? "")}
                  onChange={(e) => setCfg({ prompt: e.target.value })}
                  className={`${inputCls} resize-y`}
                  style={inputStyle}
                />
              </div>
            </>
          )}

          {selectedNode.node_type === "analyze_video" && (
            <>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Video File Path (or Template)</label>
                <input
                  value={String(cfg.file_path ?? "{{trigger.file_path}}")}
                  onChange={(e) => setCfg({ file_path: e.target.value })}
                  className={`${inputCls} font-mono`}
                  style={inputStyle}
                  placeholder="{{trigger.file_path}}"
                />
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Asset Vault Hash (Optional)</label>
                <input
                  value={String(cfg.asset_hash ?? "{{trigger.asset_hash}}")}
                  onChange={(e) => setCfg({ asset_hash: e.target.value })}
                  className={`${inputCls} font-mono`}
                  style={inputStyle}
                  placeholder="{{trigger.asset_hash}}"
                />
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Creative Director Goal</label>
                <textarea
                  rows={3}
                  value={String(cfg.creative_goal ?? "")}
                  onChange={(e) => setCfg({ creative_goal: e.target.value })}
                  className={`${inputCls} resize-y`}
                  style={inputStyle}
                  placeholder="Maximize 3-second hook retention and platform-native captions..."
                />
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Target Platforms (comma separated)</label>
                <input
                  value={
                    Array.isArray(cfg.platforms)
                      ? (cfg.platforms as string[]).join(", ")
                      : "tiktok, instagram, youtube, x, linkedin"
                  }
                  onChange={(e) =>
                    setCfg({
                      platforms: e.target.value
                        .split(",")
                        .map((s) => s.trim().toLowerCase())
                        .filter(Boolean),
                    })
                  }
                  className={`${inputCls} font-mono`}
                  style={inputStyle}
                />
              </div>
              <label className="flex items-center gap-2 text-[11.5px] cursor-pointer">
                <input
                  type="checkbox"
                  checked={cfg.auto_hibernate_social !== false}
                  onChange={(e) => setCfg({ auto_hibernate_social: e.target.checked })}
                />
                Auto-hibernate Social tabs if VRAM &lt; 900 MB
              </label>
            </>
          )}

          {selectedNode.node_type === "generate_social_pack" && (
            <>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Source Content / Analysis Template</label>
                <textarea
                  rows={3}
                  value={String(cfg.source_text ?? "{{steps.step_1.ai_summary}}")}
                  onChange={(e) => setCfg({ source_text: e.target.value })}
                  className={`${inputCls} resize-y`}
                  style={inputStyle}
                />
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Brand Voice</label>
                <input
                  value={String(cfg.brand_voice ?? "sharp, creator-native, retention-first")}
                  onChange={(e) => setCfg({ brand_voice: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                />
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Target Platforms (comma separated)</label>
                <input
                  value={
                    Array.isArray(cfg.platforms)
                      ? (cfg.platforms as string[]).join(", ")
                      : "tiktok, instagram, youtube, x, linkedin"
                  }
                  onChange={(e) =>
                    setCfg({
                      platforms: e.target.value
                        .split(",")
                        .map((s) => s.trim().toLowerCase())
                        .filter(Boolean),
                    })
                  }
                  className={`${inputCls} font-mono`}
                  style={inputStyle}
                />
              </div>
            </>
          )}

          {selectedNode.node_type === "extract_storyboard_beats" && (
            <>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Target Storyboard</label>
                <select
                  value={String(cfg.board_id ?? "")}
                  onChange={(e) => setCfg({ board_id: e.target.value })}
                  className={inputCls}
                  style={inputStyle}
                >
                  <option value="">Active / First Storyboard</option>
                  {storyboards.map((b) => (
                    <option key={b.id} value={b.id}>
                      {b.name} ({b.aspect_ratio})
                    </option>
                  ))}
                </select>
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">Analyzed Video Asset Hash</label>
                <input
                  value={String(cfg.asset_hash ?? "{{steps.step_analyze.asset_hash}}")}
                  onChange={(e) => setCfg({ asset_hash: e.target.value })}
                  className={`${inputCls} font-mono`}
                  style={inputStyle}
                />
              </div>
            </>
          )}

          {selectedNode.node_type === "social_publish_pack" && (
            <>
              <div className="space-y-1.5">
                <label className="flex items-center gap-2 text-[11.5px] cursor-pointer">
                  <input
                    type="checkbox"
                    checked={cfg.save_drafts !== false}
                    onChange={(e) => setCfg({ save_drafts: e.target.checked })}
                  />
                  Save finalized edited posts to Caption Vault
                </label>
                <label className="flex items-center gap-2 text-[11.5px] cursor-pointer">
                  <input
                    type="checkbox"
                    checked={cfg.create_publish_tasks !== false}
                    onChange={(e) => setCfg({ create_publish_tasks: e.target.checked })}
                  />
                  Create Today publish checklist tasks
                </label>
                <label className="flex items-center gap-2 text-[11.5px] cursor-pointer">
                  <input
                    type="checkbox"
                    checked={cfg.copy_to_clipboard !== false}
                    onChange={(e) => setCfg({ copy_to_clipboard: e.target.checked })}
                  />
                  Copy primary post to OS Clipboard
                </label>
                <label className="flex items-center gap-2 text-[11.5px] cursor-pointer">
                  <input
                    type="checkbox"
                    checked={cfg.open_social_space !== false}
                    onChange={(e) => setCfg({ open_social_space: e.target.checked })}
                  />
                  Open logged-in Social Space in Split-View with Caption Vault
                </label>
              </div>
              <div className="space-y-1">
                <label className="text-[10.5px] opacity-70">
                  Optional Auto-Post Webhook URL (Make / n8n / Zapier / Buffer)
                </label>
                <input
                  value={String(cfg.webhook_url ?? "")}
                  onChange={(e) => setCfg({ webhook_url: e.target.value })}
                  className={`${inputCls} font-mono`}
                  style={inputStyle}
                  placeholder="https://hook.make.com/..."
                />
              </div>
              <div className="grid grid-cols-2 gap-1.5">
                <div className="space-y-1">
                  <label className="text-[10px] opacity-65">External Social MCP Server</label>
                  <select
                    value={String(cfg.mcp_server_id ?? "")}
                    onChange={(e) => setCfg({ mcp_server_id: e.target.value })}
                    className={inputCls}
                    style={inputStyle}
                  >
                    <option value="">None</option>
                    {mcpServers.map((s) => (
                      <option key={s.id} value={s.id}>
                        {s.name}
                      </option>
                    ))}
                  </select>
                </div>
                <div className="space-y-1">
                  <label className="text-[10px] opacity-65">MCP Publish Tool</label>
                  <input
                    value={String(cfg.mcp_tool_name ?? "")}
                    onChange={(e) => setCfg({ mcp_tool_name: e.target.value })}
                    className={`${inputCls} font-mono`}
                    style={inputStyle}
                    placeholder="publish_post"
                  />
                </div>
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
};
