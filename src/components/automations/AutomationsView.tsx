import React, { useEffect, useMemo, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Clock,
  Film,
  FlaskConical,
  FolderOpen,
  GitBranch,
  History,
  ListOrdered,
  Loader2,
  Lock,
  Play,
  Plus,
  Save,
  Search,
  ShieldCheck,
  Sparkles,
  Trash2,
  WifiOff,
  Workflow,
  X,
  XCircle,
  Zap,
} from "lucide-react";
import { backdropVariants, modalVariants, springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type {
  Automation,
  AutomationActionCard,
  AutomationLane,
  AutomationNodeType,
  AutomationRun,
  AutomationStepLog,
  VideoAnalysisProgressEvent,
} from "../../types";
import { AiActionCard } from "../common/AiActionCard";
import {
  AUTOMATION_TEMPLATES,
  LANE_META,
  NODE_CATALOG,
  getNodeLane,
  getNodeMeta,
  getTriggerMeta,
  isWorkflowHybridExternal,
  makeNewNode,
} from "./automationCatalog";
import { AutomationGraphCanvas } from "./AutomationGraphCanvas";
import { AutomationInspector } from "./AutomationInspector";

const CATEGORIES: Array<"Pulse Productivity" | "AI & MCP" | "Workspace & OS" | "Flow & Safety"> = [
  "Pulse Productivity",
  "AI & MCP",
  "Workspace & OS",
  "Flow & Safety",
];

export const AutomationsView: React.FC = () => {
  const {
    automations,
    automationRuns,
    automationStatus,
    selectedAutomationId,
    setSelectedAutomationId,
    highlightedNodeId,
    refreshAutomations,
    runAutomation,
    storyboards,
    socialAccounts,
    mcpServers,
    mcpTools,
    setActiveReviewRunId,
    pushToast,
  } = usePulse();

  const videoUploadRef = React.useRef<HTMLInputElement>(null);
  const [videoPipelineBusy, setVideoPipelineBusy] = useState(false);
  const [videoProgress, setVideoProgress] = useState<VideoAnalysisProgressEvent | null>(null);

  useEffect(() => {
    const unlisten = api.onEvent<VideoAnalysisProgressEvent>(
      "pulse://video-analysis-progress",
      (ev) => {
        setVideoProgress(ev.percent >= 100 ? null : ev);
      }
    );
    return () => {
      void unlisten.then((fn) => fn());
    };
  }, []);

  const handleVideoPipelineFile = async (file: File) => {
    setVideoPipelineBusy(true);
    setVideoProgress({
      stage: "uploading",
      percent: 5,
      detail: `Streaming "${file.name}" into Pulse Vault (zero-freeze)...`,
      asset_hash: "",
    });
    try {
      const asset = await api.uploadAssetFile(file);
      const run = await api.triggerVideoAutomation({
        pathOrHash: asset.hash,
        fileName: file.name,
      });
      await refreshAutomations();
      setShowLogs(true);
      setExpandedRunId(run.id);
      if (run.status === "waiting_approval") {
        setActiveReviewRunId(run.id);
      } else if (run.status === "failed") {
        pushToast(`Video pipeline failed: ${run.error_message ?? "check run logs"}`, "error");
      }
    } catch (e) {
      pushToast(`Video automation failed: ${String(e)}`, "error");
    } finally {
      setVideoPipelineBusy(false);
      setVideoProgress(null);
    }
  };

  const [selectedAutoId, setSelectedAutoIdState] = useState<string | null>(selectedAutomationId);
  const setSelectedAutoId = (id: string | null) => {
    setSelectedAutoIdState(id);
    setSelectedAutomationId(id);
  };
  const [copilotPrompt, setCopilotPrompt] = useState("");
  const [copilotBuilding, setCopilotBuilding] = useState(false);
  const [copilotCard, setCopilotCard] = useState<{
    engine: string;
    summary: string;
    card: AutomationActionCard;
  } | null>(null);

  useEffect(() => {
    if (selectedAutomationId && selectedAutomationId !== selectedAutoId) {
      setSelectedAutoIdState(selectedAutomationId);
    }
  }, [selectedAutomationId]);

  useEffect(() => {
    if (highlightedNodeId) {
      setSelectedNodeId(highlightedNodeId);
    }
  }, [highlightedNodeId]);
  const [draft, setDraft] = useState<Automation | null>(null);
  const [dirty, setDirty] = useState(false);
  const [selectedNodeId, setSelectedNodeId] = useState<string>("__trigger__");
  const [search, setSearch] = useState("");
  const [laneFilter, setLaneFilter] = useState<"all" | "local" | "external">("all");
  const [runningMode, setRunningMode] = useState<"idle" | "live" | "dry">("idle");
  const [showLogs, setShowLogs] = useState(false);
  const [expandedRunId, setExpandedRunId] = useState<string | null>(null);
  const [addNodeOpen, setAddNodeOpen] = useState(false);
  const [templatesOpen, setTemplatesOpen] = useState(false);
  const [scopeOpen, setScopeOpen] = useState(false);
  const [customPayloadOpen, setCustomPayloadOpen] = useState(false);
  const [customPayloadText, setCustomPayloadText] = useState(
    '{\n  "title": "Test Automation Run",\n  "content": "https://www.tiktok.com/@pulse/video/999",\n  "notes": "Triggered from Pulse Studio"\n}'
  );

  // Sync initial selection
  useEffect(() => {
    if (!selectedAutoId && automations.length > 0) {
      setSelectedAutoId(automations[0].id);
    } else if (selectedAutoId && !automations.some((a) => a.id === selectedAutoId)) {
      setSelectedAutoId(automations[0]?.id ?? null);
    }
  }, [automations, selectedAutoId]);

  useEffect(() => {
    const found = automations.find((a) => a.id === selectedAutoId) ?? null;
    if (found && (!draft || draft.id !== found.id || !dirty)) {
      setDraft(JSON.parse(JSON.stringify(found)));
      setDirty(false);
      setSelectedNodeId("__trigger__");
    } else if (!found) {
      setDraft(null);
    }
  }, [selectedAutoId, automations]);

  const filteredAutos = useMemo(() => {
    const q = search.trim().toLowerCase();
    return automations.filter((a) => {
      const hybrid = isWorkflowHybridExternal(a);
      if (laneFilter === "local" && (hybrid && !a.strict_local)) return false;
      if (laneFilter === "external" && (!hybrid || a.strict_local)) return false;
      if (!q) return true;
      return (
        a.name.toLowerCase().includes(q) ||
        a.description.toLowerCase().includes(q) ||
        String(a.trigger?.type ?? "").toLowerCase().includes(q)
      );
    });
  }, [automations, search, laneFilter]);

  const localOnlyCount = useMemo(
    () => automations.filter((a) => a.strict_local || !isWorkflowHybridExternal(a)).length,
    [automations]
  );
  const hybridCount = automations.length - localOnlyCount;

  const currentRuns = useMemo(
    () =>
      draft
        ? automationRuns.filter((r) => r.automation_id === draft.id)
        : automationRuns,
    [automationRuns, draft]
  );

  const pendingApprovals = useMemo(
    () => automationRuns.filter((r) => r.status === "waiting_approval"),
    [automationRuns]
  );

  const latestStepLogs = useMemo(() => {
    const map: Record<string, AutomationStepLog> = {};
    const latest = currentRuns[0];
    if (latest) {
      for (const s of latest.steps_log) {
        map[s.node_id] = s;
      }
    }
    return map;
  }, [currentRuns]);

  const patchDraft = (fn: (prev: Automation) => Automation) => {
    setDraft((prev) => {
      if (!prev) return prev;
      setDirty(true);
      return fn(prev);
    });
  };

  const handleSave = async () => {
    if (!draft) return;
    try {
      const saved = await api.upsertAutomation({
        id: draft.id,
        name: draft.name,
        description: draft.description,
        icon: draft.icon,
        color: draft.color,
        enabled: draft.enabled,
        strict_local: draft.strict_local,
        builder_mode: draft.builder_mode,
        trigger: draft.trigger,
        nodes: draft.nodes,
        edges: draft.edges,
        scoped_mcp_tools: draft.scoped_mcp_tools,
      });
      setDraft(saved);
      setDirty(false);
      await refreshAutomations();
      pushToast(`Saved automation "${saved.name}"`, "success");
    } catch (e) {
      pushToast(`Save failed: ${String(e)}`, "error");
    }
  };

  const handleCreateBlank = async () => {
    try {
      const created = await api.upsertAutomation({
        name: `New Automation ${automations.length + 1}`,
        description: "Native Rust workflow",
        icon: "workflow",
        color: "#6366F1",
        enabled: true,
        strict_local: true,
        builder_mode: "linear",
        trigger: { type: "manual", hotkey: "" },
        nodes: [
          {
            id: "step_1",
            node_type: "notify",
            label: "Send Desktop Notification",
            x: 80,
            y: 110,
            config: {
              title: "Pulse Automation",
              body: "{{automation.name}} executed cleanly at {{now.time}}!",
            },
          },
        ],
        edges: [],
        scoped_mcp_tools: [],
      });
      await refreshAutomations();
      setSelectedAutoId(created.id);
      setDraft(created);
      setDirty(false);
      setSelectedNodeId("__trigger__");
      pushToast(`Created "${created.name}"`, "success");
    } catch (e) {
      pushToast(String(e), "error");
    }
  };

  const handleInstallTemplate = async (idx: number) => {
    const tpl = AUTOMATION_TEMPLATES[idx];
    if (!tpl) return;
    try {
      const created = await api.upsertAutomation(tpl.input);
      await refreshAutomations();
      setSelectedAutoId(created.id);
      setDraft(created);
      setDirty(false);
      setTemplatesOpen(false);
      pushToast(`Created workflow from template "${created.name}"`, "success");
    } catch (e) {
      pushToast(String(e), "error");
    }
  };

  const handleToggleEnabled = async (auto: Automation) => {
    try {
      const updated = await api.setAutomationEnabled(auto.id, !auto.enabled);
      if (draft && draft.id === auto.id) {
        setDraft((p) => (p ? { ...p, enabled: updated.enabled } : p));
      }
      await refreshAutomations();
      pushToast(
        updated.enabled ? `Enabled "${updated.name}"` : `Paused "${updated.name}"`,
        updated.enabled ? "success" : "info"
      );
    } catch (e) {
      pushToast(String(e), "error");
    }
  };

  const handleToggleStrictLocal = async () => {
    if (!draft) return;
    const nextVal = !draft.strict_local;
    try {
      const updated = await api.setAutomationStrictLocal(draft.id, nextVal);
      setDraft((p) => (p ? { ...p, strict_local: updated.strict_local } : p));
      await refreshAutomations();
      pushToast(
        updated.strict_local
          ? `Strict Local / Offline Mode ON — cloud & external network nodes locked out`
          : `Strict Local Mode OFF — external HTTP, Cloud AI & remote MCP allowed`,
        updated.strict_local ? "success" : "info"
      );
    } catch (e) {
      pushToast(String(e), "error");
    }
  };

  const handleDelete = async (auto: Automation) => {
    try {
      await api.deleteAutomation(auto.id);
      await refreshAutomations();
      pushToast(`Deleted automation "${auto.name}"`, "info");
    } catch (e) {
      pushToast(String(e), "error");
    }
  };

  const handleExecute = async (dryRun: boolean) => {
    if (!draft || runningMode !== "idle") return;
    if (dirty) {
      await handleSave();
    }
    let payload: Record<string, unknown> = { source: dryRun ? "dry_run" : "manual" };
    if (customPayloadOpen) {
      try {
        payload = JSON.parse(customPayloadText || "{}");
      } catch {
        pushToast("Invalid test payload JSON — using default payload", "warning");
      }
    }
    setRunningMode(dryRun ? "dry" : "live");
    try {
      const res = await runAutomation(draft.id, payload, dryRun);
      if (res) {
        setShowLogs(true);
        setExpandedRunId(res.id);
      }
    } finally {
      setRunningMode("idle");
    }
  };

  const handleAddNode = (nodeType: AutomationNodeType) => {
    if (!draft) return;
    const node = makeNewNode(nodeType, draft.nodes);
    patchDraft((prev) => {
      const prevLast = prev.nodes[prev.nodes.length - 1];
      const nextEdges =
        prevLast && prevLast.node_type !== "condition"
          ? [
              ...prev.edges,
              {
                id: `edge-${Date.now()}-${Math.random().toString(36).slice(2, 5)}`,
                from: prevLast.id,
                to: node.id,
                condition_branch: null,
              },
            ]
          : prev.edges;
      return {
        ...prev,
        nodes: [...prev.nodes, node],
        edges: nextEdges,
      };
    });
    setSelectedNodeId(node.id);
    setAddNodeOpen(false);
  };

  const handleDeleteNode = (nodeId: string) => {
    patchDraft((prev) => ({
      ...prev,
      nodes: prev.nodes.filter((n) => n.id !== nodeId),
      edges: prev.edges.filter((e) => e.from !== nodeId && e.to !== nodeId),
    }));
    if (selectedNodeId === nodeId) setSelectedNodeId("__trigger__");
  };

  const handleMoveLinear = (idx: number, dir: -1 | 1) => {
    patchDraft((prev) => {
      const target = idx + dir;
      if (target < 0 || target >= prev.nodes.length) return prev;
      const copy = [...prev.nodes];
      const [item] = copy.splice(idx, 1);
      copy.splice(target, 0, item);
      // Rebuild linear chain edges cleanly if in linear mode
      const rebuiltEdges =
        prev.builder_mode === "linear"
          ? copy.slice(0, -1).map((n, i) => ({
              id: `e-lin-${i}`,
              from: n.id,
              to: copy[i + 1].id,
              condition_branch: null,
            }))
          : prev.edges;
      return { ...prev, nodes: copy, edges: rebuiltEdges };
    });
  };

  const handleAutoLayout = () => {
    patchDraft((prev) => {
      const laid = prev.nodes.map((n, i) => ({
        ...n,
        x: 80 + (i % 4) * 320,
        y: 110 + Math.floor(i / 4) * 180,
      }));
      return { ...prev, nodes: laid };
    });
  };

  const handleResolveApproval = async (runId: string, approved: boolean) => {
    try {
      const res = await api.resolveAutomationApproval(runId, approved);
      await refreshAutomations();
      pushToast(
        approved
          ? `Approved & resumed workflow (${res.status})`
          : "Rejected workflow at approval gate",
        approved ? "success" : "warning"
      );
      setShowLogs(true);
      setExpandedRunId(res.id);
    } catch (e) {
      pushToast(String(e), "error");
    }
  };

  const toggleScopedTool = (qualified: string) => {
    patchDraft((prev) => {
      const exists = prev.scoped_mcp_tools.includes(qualified);
      return {
        ...prev,
        scoped_mcp_tools: exists
          ? prev.scoped_mcp_tools.filter((x) => x !== qualified)
          : [...prev.scoped_mcp_tools, qualified],
      };
    });
  };

  const webhookBaseUrl = automationStatus?.webhook_base_url ?? "http://127.0.0.1:41937/webhook";

  return (
    <div className="h-full w-full flex overflow-hidden" style={{ backgroundColor: "var(--bg-canvas)" }}>
      {/* LEFT RAIL: Saved Automations List & Engine Telemetry */}
      <aside
        className="w-[272px] shrink-0 border-r flex flex-col overflow-hidden"
        style={{ backgroundColor: "var(--bg-rail)", borderColor: "var(--border-subtle)" }}
      >
        <div className="p-3 border-b space-y-2.5 shrink-0" style={{ borderColor: "var(--border-subtle)" }}>
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2">
              <div
                className="w-7 h-7 rounded-lg flex items-center justify-center"
                style={{ backgroundColor: "var(--accent-soft)", color: "var(--accent-hover)" }}
              >
                <Workflow className="w-4 h-4" />
              </div>
              <div>
                <h1 className="text-xs font-semibold leading-tight">Automations</h1>
                <p className="text-[10px] font-mono opacity-55">Rust · MCP · Local AI</p>
              </div>
            </div>
            <div className="flex items-center gap-1">
              <button
                onClick={() => setTemplatesOpen(true)}
                className="px-2 py-1 rounded-lg border text-[10.5px] font-medium hover:bg-white/5 cursor-pointer"
                style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                title="Browse starter templates"
              >
                Templates
              </button>
              <button
                onClick={() => void handleCreateBlank()}
                className="p-1.5 rounded-lg text-white cursor-pointer hover:brightness-110"
                style={{ backgroundColor: "var(--accent)" }}
                title="Create new automation"
              >
                <Plus className="w-3.5 h-3.5" />
              </button>
            </div>
          </div>

          {/* Live 3-Lane Execution Telemetry & GPU Auto-Unload */}
          <div className="space-y-1.5 font-mono text-[9.5px]">
            <div className="grid grid-cols-3 gap-1">
              <div
                className="px-1.5 py-1 rounded-lg border"
                style={{ backgroundColor: LANE_META.native_local.bg, borderColor: LANE_META.native_local.border }}
                title="Native Local Lane (Parallel, Zero AI, Zero Network)"
              >
                <div className="opacity-70 text-[8.5px]" style={{ color: LANE_META.native_local.color }}>
                  LOCAL
                </div>
                <div className="font-semibold text-emerald-300">
                  {automationStatus?.native_lane_active ? `${automationStatus.native_lane_active} run` : "READY"}
                </div>
              </div>
              <div
                className="px-1.5 py-1 rounded-lg border"
                style={{ backgroundColor: LANE_META.local_gpu.bg, borderColor: LANE_META.local_gpu.border }}
                title={`Local AI Lane (Concurrency=1) · Free VRAM: ${automationStatus?.gpu_vram_free_mb ?? 0} / ${automationStatus?.gpu_vram_total_mb ?? 0} MB`}
              >
                <div className="opacity-70 text-[8.5px]" style={{ color: LANE_META.local_gpu.color }}>
                  LOCAL AI
                </div>
                <div className="font-semibold text-cyan-300 truncate">
                  {automationStatus?.gpu_lane_busy
                    ? `BUSY${automationStatus.gpu_lane_queued ? `+${automationStatus.gpu_lane_queued}` : ""}`
                    : automationStatus?.gpu_vram_free_mb
                      ? `${(automationStatus.gpu_vram_free_mb / 1024).toFixed(1)}G`
                      : "IDLE"}
                </div>
              </div>
              <div
                className="px-1.5 py-1 rounded-lg border"
                style={{ backgroundColor: LANE_META.external_cloud.bg, borderColor: LANE_META.external_cloud.border }}
                title="External / Cloud & Remote MCP Async Network Pool (Concurrency=6)"
              >
                <div className="opacity-70 text-[8.5px]" style={{ color: LANE_META.external_cloud.color }}>
                  CLOUD
                </div>
                <div className="font-semibold text-purple-300">
                  {automationStatus?.external_lane_active ? `${automationStatus.external_lane_active} net` : "POOL"}
                </div>
              </div>
            </div>

            <div className="flex items-center justify-between px-2 py-1 rounded-lg border text-[9.5px]" style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}>
              <span className="opacity-65 flex items-center gap-1">
                <FolderOpen className="w-2.5 h-2.5 text-cyan-400" />
                {automationStatus?.watched_folders ?? 0} dir · GPU Unload
              </span>
              <select
                value={automationStatus?.gpu_idle_unload_mins ?? 15}
                onChange={async (e) => {
                  const mins = Number(e.target.value);
                  await api.setGpuIdleUnloadMins(mins);
                  await refreshAutomations();
                  pushToast(
                    mins === 0
                      ? "Local GPU Idle Auto-Unload disabled"
                      : `Local GPU auto-unloads after ${mins}m idle to free VRAM`,
                    "info"
                  );
                }}
                className="bg-transparent font-mono text-[9.5px] outline-none cursor-pointer text-cyan-300"
              >
                <option value={0} className="bg-zinc-900">Off</option>
                <option value={5} className="bg-zinc-900">5m</option>
                <option value={15} className="bg-zinc-900">15m</option>
                <option value={30} className="bg-zinc-900">30m</option>
              </select>
            </div>
          </div>

          {/* Quick Lane Filter Pills: All | Local Only | Hybrid / External */}
          <div
            className="grid grid-cols-3 gap-0.5 p-0.5 rounded-lg border text-[10px] font-medium"
            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
          >
            {(
              [
                { id: "all", label: `All (${automations.length})` },
                { id: "local", label: `Local (${localOnlyCount})` },
                { id: "external", label: `Hybrid (${hybridCount})` },
              ] as const
            ).map((tab) => {
              const active = laneFilter === tab.id;
              return (
                <button
                  key={tab.id}
                  onClick={() => setLaneFilter(tab.id)}
                  className="relative py-1 rounded-md cursor-pointer transition-colors"
                  style={{ color: active ? "var(--accent-hover)" : "var(--text-muted)" }}
                >
                  {active && (
                    <motion.span
                      layoutId="auto-lane-filter"
                      transition={springs.pill}
                      className="absolute inset-0 rounded-md"
                      style={{ backgroundColor: "var(--accent-soft)" }}
                    />
                  )}
                  <span className="relative z-10">{tab.label}</span>
                </button>
              );
            })}
          </div>

          {/* Search */}
          <div
            className="flex items-center gap-1.5 px-2.5 h-7 rounded-lg border"
            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
          >
            <Search className="w-3.5 h-3.5 opacity-45 shrink-0" />
            <input
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Filter automations..."
              className="flex-1 bg-transparent text-xs outline-none min-w-0"
            />
          </div>
        </div>

        {/* Flows List */}
        <div className="flex-1 overflow-y-auto p-2 space-y-1.5">
          {filteredAutos.map((auto) => {
            const active = selectedAutoId === auto.id;
            const tMeta = getTriggerMeta(String(auto.trigger?.type ?? "manual"));
            const lastRun = automationRuns.find((r) => r.automation_id === auto.id);
            return (
              <div
                key={auto.id}
                onClick={() => setSelectedAutoId(auto.id)}
                className="group p-2.5 rounded-xl border cursor-pointer transition-all"
                style={{
                  backgroundColor: active ? "var(--accent-soft)" : "var(--bg-surface)",
                  borderColor: active ? "var(--accent-border)" : "var(--border-subtle)",
                }}
              >
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5">
                      <span
                        className="w-2 h-2 rounded-full shrink-0"
                        style={{ backgroundColor: auto.enabled ? "#10B981" : "#64748B" }}
                      />
                      <span className="text-xs font-semibold truncate">{auto.name}</span>
                    </div>
                    <p className="text-[10.5px] opacity-55 line-clamp-2 mt-0.5 leading-snug">
                      {auto.description || "No description"}
                    </p>
                  </div>
                  <button
                    onClick={(e) => {
                      e.stopPropagation();
                      void handleToggleEnabled(auto);
                    }}
                    className="w-8 h-4.5 rounded-full relative transition-colors shrink-0 cursor-pointer mt-0.5"
                    style={{
                      backgroundColor: auto.enabled ? "#10B981" : "rgba(148,163,184,0.25)",
                    }}
                    title={auto.enabled ? "Disable automation" : "Enable automation"}
                  >
                    <span
                      className="absolute top-0.5 w-3.5 h-3.5 rounded-full bg-white transition-all"
                      style={{ left: auto.enabled ? 16 : 2 }}
                    />
                  </button>
                </div>

                <div className="flex items-center justify-between gap-2 mt-2 pt-1.5 border-t border-white/5 text-[10px] font-mono">
                  <div className="flex items-center gap-1 min-w-0">
                    <span
                      className="px-1.5 py-0.5 rounded shrink-0"
                      style={{ backgroundColor: `${tMeta.color}20`, color: tMeta.color }}
                    >
                      {tMeta.shortLabel}
                    </span>
                    {auto.strict_local ? (
                      <span
                        className="px-1.5 py-0.5 rounded shrink-0"
                        style={{ backgroundColor: "rgba(16,185,129,0.16)", color: "#34D399" }}
                        title="Strict Local / Offline Mode active"
                      >
                        LOCAL
                      </span>
                    ) : isWorkflowHybridExternal(auto) ? (
                      <span
                        className="px-1.5 py-0.5 rounded shrink-0"
                        style={{ backgroundColor: "rgba(168,85,247,0.16)", color: "#C084FC" }}
                        title="Uses External HTTP / Cloud / Remote MCP lane"
                      >
                        HYBRID
                      </span>
                    ) : null}
                  </div>
                  <div className="flex items-center gap-1.5 opacity-65 shrink-0">
                    <span>{auto.nodes.length} steps</span>
                    <span>·</span>
                    <span>{auto.run_count} runs</span>
                    {lastRun && (
                      <span
                        className="w-1.5 h-1.5 rounded-full"
                        style={{
                          backgroundColor:
                            lastRun.status === "failed"
                              ? "#F43F5E"
                              : lastRun.status === "waiting_approval"
                                ? "#F59E0B"
                                : "#10B981",
                        }}
                        title={`Last run: ${lastRun.status}`}
                      />
                    )}
                  </div>
                </div>
              </div>
            );
          })}
          {filteredAutos.length === 0 && (
            <div className="p-6 text-center text-xs opacity-50 space-y-2">
              <p>No matching automations.</p>
              <button
                onClick={() => setTemplatesOpen(true)}
                className="px-3 py-1.5 rounded-lg border text-xs cursor-pointer hover:bg-white/5"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                Explore Templates
              </button>
            </div>
          )}
        </div>
      </aside>

      {/* MAIN STUDIO WORKSPACE */}
      {!draft ? (
        <div className="flex-1 flex flex-col items-center justify-center gap-3 text-center p-8">
          <Workflow className="w-10 h-10 opacity-30" />
          <div className="text-sm font-semibold">Select or Create an Automation</div>
          <p className="text-xs opacity-60 max-w-sm">
            Chain Pulse Tasks, Storyboards, Caption Vault, Focus Shield, Local GPU AI, and connected MCP tools natively in Rust.
          </p>
          <button
            onClick={() => void handleCreateBlank()}
            className="px-4 py-2 rounded-xl text-xs font-semibold text-white cursor-pointer"
            style={{ backgroundColor: "var(--accent)" }}
          >
            + Create First Automation
          </button>
        </div>
      ) : (
        <div className="flex-1 flex flex-col min-w-0 min-h-0 overflow-hidden">
          {/* Top Studio Toolbar */}
          <div
            className="h-12 shrink-0 px-3.5 border-b flex items-center justify-between gap-2"
            style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
          >
            <div className="flex items-center gap-2 min-w-0 flex-1">
              <input
                value={draft.name}
                onChange={(e) => patchDraft((p) => ({ ...p, name: e.target.value }))}
                className="bg-transparent text-sm font-semibold outline-none min-w-[180px] max-w-[460px] flex-1 px-1.5 py-0.5 rounded hover:bg-white/5 focus:bg-white/5"
              />
              {dirty && (
                <span className="text-[10px] font-mono px-1.5 py-0.5 rounded bg-amber-500/15 text-amber-300 shrink-0">
                  unsaved
                </span>
              )}
            </div>

            <div className="flex items-center gap-1.5 shrink-0">
              {/* Quick Video Drop → AI Analysis → Taste Review → Social Publish Launcher */}
              <input
                ref={videoUploadRef}
                type="file"
                accept="video/*"
                className="hidden"
                onChange={(e) => {
                  const f = e.target.files?.[0];
                  if (f) void handleVideoPipelineFile(f);
                  e.target.value = "";
                }}
              />
              <button
                disabled={videoPipelineBusy}
                onClick={() => videoUploadRef.current?.click()}
                className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg border text-[11px] font-semibold cursor-pointer hover:brightness-110 disabled:opacity-50"
                style={{
                  backgroundColor: "rgba(236,72,153,0.16)",
                  borderColor: "rgba(236,72,153,0.45)",
                  color: "#F9A8D4",
                }}
                title="Pick any video file to run AI Analysis → Multi-Platform Captions → Editable Taste Review → Social Stage/Post"
              >
                {videoPipelineBusy ? (
                  <Loader2 className="w-3.5 h-3.5 animate-spin" />
                ) : (
                  <Film className="w-3.5 h-3.5" />
                )}
                <span className="hidden xl:inline">
                  {videoPipelineBusy ? "Analyzing Video..." : "Video → Social"}
                </span>
              </button>

              {/* Builder Mode Segmented Switch: Linear vs Graph */}
              <div
                className="flex items-center p-0.5 rounded-lg border"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
              >
                {(
                  [
                    { id: "linear", label: "Linear", icon: <ListOrdered className="w-3.5 h-3.5" /> },
                    { id: "graph", label: "Graph", icon: <GitBranch className="w-3.5 h-3.5" /> },
                  ] as const
                ).map((m) => {
                  const active = draft.builder_mode === m.id;
                  return (
                    <button
                      key={m.id}
                      onClick={() => patchDraft((p) => ({ ...p, builder_mode: m.id }))}
                      className="relative flex items-center gap-1 px-2.5 py-1 rounded-md text-[11px] font-medium cursor-pointer"
                      style={{ color: active ? "var(--accent-hover)" : "var(--text-muted)" }}
                    >
                      {active && (
                        <motion.span
                          layoutId="auto-builder-mode"
                          transition={springs.pill}
                          className="absolute inset-0 rounded-md"
                          style={{ backgroundColor: "var(--accent-soft)" }}
                        />
                      )}
                      <span className="relative z-10 flex items-center gap-1">
                        {m.icon}
                        {m.label}
                      </span>
                    </button>
                  );
                })}
              </div>

              {/* Strict Local / Offline Mode Per-Workflow Guard */}
              <button
                onClick={() => void handleToggleStrictLocal()}
                className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg border text-[11px] font-medium cursor-pointer transition-all"
                style={{
                  backgroundColor: draft.strict_local
                    ? "rgba(16, 185, 129, 0.16)"
                    : "var(--bg-canvas)",
                  borderColor: draft.strict_local
                    ? "rgba(16, 185, 129, 0.48)"
                    : "var(--border-subtle)",
                  color: draft.strict_local ? "#34D399" : "var(--text-secondary)",
                }}
                title="Strict Local / Offline Mode: locks out all Cloud AI, External HTTP, Cloud Fallback, and Remote HTTP MCP steps so sensitive data never leaves this PC."
              >
                {draft.strict_local ? (
                  <ShieldCheck className="w-3.5 h-3.5" />
                ) : (
                  <WifiOff className="w-3.5 h-3.5 opacity-65" />
                )}
                <span className="hidden 2xl:inline">
                  {draft.strict_local ? "Strict Local ON" : "Strict Local"}
                </span>
              </button>

              {/* MCP Security Scope Button */}
              <button
                onClick={() => setScopeOpen((v) => !v)}
                className="flex items-center gap-1 px-2 py-1.5 rounded-lg border text-[11px] font-medium cursor-pointer hover:bg-white/5"
                style={{
                  borderColor:
                    draft.scoped_mcp_tools.length > 0 ? "rgba(16,185,129,0.45)" : "var(--border-subtle)",
                  color: draft.scoped_mcp_tools.length > 0 ? "#34D399" : "var(--text-secondary)",
                }}
                title="Restrict which external MCP tools this workflow is permitted to execute"
              >
                <Lock className="w-3.5 h-3.5" />
                <span className="hidden xl:inline">
                  MCP Scope {draft.scoped_mcp_tools.length > 0 ? `(${draft.scoped_mcp_tools.length})` : ""}
                </span>
              </button>

              {/* Test Payload Toggle */}
              <button
                onClick={() => setCustomPayloadOpen((v) => !v)}
                className="px-2 py-1.5 rounded-lg border text-[11px] font-mono cursor-pointer hover:bg-white/5"
                style={{
                  borderColor: customPayloadOpen ? "var(--accent-border)" : "var(--border-subtle)",
                  color: customPayloadOpen ? "var(--accent-hover)" : "var(--text-muted)",
                }}
                title="Pass custom JSON trigger payload for manual runs / dry-runs"
              >
                {"{ }"}
              </button>

              {/* Dry-Run */}
              <button
                disabled={runningMode !== "idle"}
                onClick={() => void handleExecute(true)}
                className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg border text-[11px] font-medium cursor-pointer hover:bg-cyan-500/10 text-cyan-300 disabled:opacity-50"
                style={{ borderColor: "rgba(34,211,238,0.35)" }}
                title="Simulate every step & template variable without side effects"
              >
                <FlaskConical className="w-3.5 h-3.5" />
                {runningMode === "dry" ? "Simulating..." : "Dry-Run"}
              </button>

              {/* Run Now */}
              <button
                disabled={runningMode !== "idle"}
                onClick={() => void handleExecute(false)}
                className="flex items-center gap-1 px-3 py-1.5 rounded-lg text-[11px] font-semibold text-white cursor-pointer hover:brightness-110 disabled:opacity-50"
                style={{ backgroundColor: "#10B981" }}
              >
                <Play className="w-3.5 h-3.5" />
                {runningMode === "live" ? "Running..." : "Run"}
              </button>

              {/* Save */}
              <button
                onClick={() => void handleSave()}
                className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg text-[11px] font-semibold text-white cursor-pointer hover:brightness-110"
                style={{ backgroundColor: "var(--accent)" }}
              >
                <Save className="w-3.5 h-3.5" />
                Save
              </button>

              {/* Logs Toggle */}
              <button
                onClick={() => setShowLogs((v) => !v)}
                className="flex items-center gap-1 px-2 py-1.5 rounded-lg border text-[11px] cursor-pointer hover:bg-white/5"
                style={{
                  backgroundColor: showLogs ? "var(--accent-soft)" : "transparent",
                  borderColor: showLogs ? "var(--accent-border)" : "var(--border-subtle)",
                  color: showLogs ? "var(--accent-hover)" : "var(--text-secondary)",
                }}
              >
                <History className="w-3.5 h-3.5" />
                <span className="font-mono text-[10.5px]">{currentRuns.length}</span>
              </button>

              <button
                onClick={() => void handleDelete(draft)}
                className="p-1.5 rounded-lg hover:bg-rose-500/15 hover:text-rose-400 cursor-pointer"
                style={{ color: "var(--text-muted)" }}
                title="Delete Automation"
              >
                <Trash2 className="w-3.5 h-3.5" />
              </button>
            </div>
          </div>

          {/* Live Video Vision + Whisper Stage Progress Bar */}
          {videoProgress && (
            <div
              className="px-4 py-2 border-b flex items-center gap-3 shrink-0"
              style={{
                background: "linear-gradient(90deg, rgba(236,72,153,0.14), rgba(34,211,238,0.10))",
                borderColor: "rgba(236,72,153,0.35)",
              }}
            >
              <Loader2 className="w-3.5 h-3.5 text-pink-400 animate-spin shrink-0" />
              <div className="flex-1 min-w-0">
                <div className="flex items-center justify-between text-[11px] mb-1">
                  <span className="font-medium text-pink-100 truncate">{videoProgress.detail}</span>
                  <span className="font-mono text-[10px] text-cyan-300 shrink-0 ml-2">
                    {videoProgress.percent}%
                  </span>
                </div>
                <div className="w-full h-1.5 rounded-full bg-black/40 overflow-hidden">
                  <div
                    className="h-full rounded-full transition-all duration-300"
                    style={{
                      width: `${videoProgress.percent}%`,
                      background: "linear-gradient(90deg, #EC4899, #22D3EE)",
                    }}
                  />
                </div>
              </div>
            </div>
          )}

          {/* Pending Human Approval Gate Banner */}
          {pendingApprovals.length > 0 && (
            <div
              className="px-4 py-2.5 border-b flex flex-wrap items-center justify-between gap-2 shrink-0"
              style={{
                backgroundColor: "rgba(245, 158, 11, 0.12)",
                borderColor: "rgba(245, 158, 11, 0.35)",
              }}
            >
              {pendingApprovals.slice(0, 2).map((run) => {
                const auto = automations.find((a) => a.id === run.automation_id);
                const lastStep = run.steps_log[run.steps_log.length - 1];
                const prompt =
                  (lastStep?.output as { prompt?: string } | undefined)?.prompt ??
                  "Workflow waiting for your approval to continue.";
                return (
                  <div key={run.id} className="w-full flex items-center justify-between gap-3">
                    <div className="flex items-center gap-2 min-w-0">
                      <AlertTriangle className="w-4 h-4 text-amber-400 shrink-0" />
                      <div className="min-w-0">
                        <span className="text-xs font-semibold text-amber-200">
                          Approval Gate · {auto?.name ?? run.automation_id}:
                        </span>{" "}
                        <span className="text-xs text-amber-100/80">{prompt}</span>
                      </div>
                    </div>
                    <div className="flex items-center gap-1.5 shrink-0">
                      <button
                        onClick={() => setActiveReviewRunId(run.id)}
                        className="flex items-center gap-1 px-3 py-1 rounded-lg bg-gradient-to-r from-amber-400 to-pink-500 text-black text-[11px] font-bold cursor-pointer hover:brightness-110"
                      >
                        <Sparkles className="w-3 h-3" />
                        Review &amp; Edit Copy
                      </button>
                      <button
                        onClick={() => void handleResolveApproval(run.id, true)}
                        className="flex items-center gap-1 px-2.5 py-1 rounded-lg bg-emerald-500 text-black text-[11px] font-semibold cursor-pointer hover:brightness-110"
                      >
                        <Check className="w-3 h-3" />
                        Quick Approve
                      </button>
                      <button
                        onClick={() => void handleResolveApproval(run.id, false)}
                        className="flex items-center gap-1 px-2.5 py-1 rounded-lg border border-rose-500/40 text-rose-300 text-[11px] font-medium cursor-pointer hover:bg-rose-500/15"
                      >
                        <X className="w-3 h-3" />
                        Reject
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          )}

          {/* Optional Custom Trigger JSON Payload Bar */}
          {customPayloadOpen && (
            <div
              className="px-4 py-2.5 border-b flex items-start gap-3 shrink-0"
              style={{ backgroundColor: "var(--bg-rail)", borderColor: "var(--border-subtle)" }}
            >
              <div className="text-[10.5px] font-mono opacity-70 pt-1 shrink-0">
                Test Trigger JSON:
              </div>
              <textarea
                rows={3}
                value={customPayloadText}
                onChange={(e) => setCustomPayloadText(e.target.value)}
                className="flex-1 px-2.5 py-1.5 rounded-lg border font-mono text-[11px] outline-none"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
              />
            </div>
          )}

          {/* Optional Scoped MCP Tools Security Panel */}
          {scopeOpen && (
            <div
              className="px-4 py-2.5 border-b space-y-2 shrink-0"
              style={{ backgroundColor: "var(--bg-rail)", borderColor: "var(--border-subtle)" }}
            >
              <div className="flex items-center justify-between text-xs">
                <span className="font-semibold flex items-center gap-1.5">
                  <Lock className="w-3.5 h-3.5 text-emerald-400" />
                  Scoped MCP Tools Allowlist (Empty = allow all connected MCP tools)
                </span>
                <button
                  onClick={() => setScopeOpen(false)}
                  className="text-xs opacity-60 hover:opacity-100 cursor-pointer"
                >
                  Done
                </button>
              </div>
              {mcpTools.length === 0 ? (
                <p className="text-[11px] opacity-55">
                  No external MCP servers connected yet — connect servers in MCP Hub to pin granular tool scopes.
                </p>
              ) : (
                <div className="flex flex-wrap gap-1.5">
                  {mcpTools.map((t) => {
                    const q = `${t.server_id}::${t.name}`;
                    const checked = draft.scoped_mcp_tools.includes(q);
                    return (
                      <button
                        key={q}
                        onClick={() => toggleScopedTool(q)}
                        className="px-2 py-1 rounded-lg border text-[10.5px] font-mono cursor-pointer transition-colors"
                        style={{
                          backgroundColor: checked ? "rgba(16,185,129,0.18)" : "var(--bg-surface)",
                          borderColor: checked ? "#10B981" : "var(--border-subtle)",
                          color: checked ? "#34D399" : "var(--text-secondary)",
                        }}
                      >
                        {checked ? "✓ " : ""}
                        {t.server_name}:{t.name}
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          )}

          {/* Co-Pilot Automation Architect Quick-Bar */}
          <div
            className="shrink-0 px-3.5 py-2 border-b space-y-2"
            style={{ backgroundColor: "var(--bg-rail)", borderColor: "var(--border-subtle)" }}
          >
            <form
              onSubmit={async (e) => {
                e.preventDefault();
                const q = copilotPrompt.trim();
                if (!q || copilotBuilding) return;
                setCopilotBuilding(true);
                try {
                  const res = await api.copilotBuildAutomation(q, draft?.id ?? null, false);
                  setCopilotCard({
                    engine: res.engine,
                    summary: res.summary,
                    card: res.action_card,
                  });
                  setCopilotPrompt("");
                } catch (err) {
                  pushToast(`Co-Pilot build failed: ${String(err)}`, "error");
                } finally {
                  setCopilotBuilding(false);
                }
              }}
              className="flex items-center gap-2"
            >
              <span
                className="w-6 h-6 rounded-lg flex items-center justify-center shrink-0"
                style={{ backgroundColor: "var(--accent-soft)", color: "var(--accent-hover)" }}
              >
                <Sparkles className="w-3.5 h-3.5" />
              </span>
              <input
                value={copilotPrompt}
                onChange={(e) => setCopilotPrompt(e.target.value)}
                placeholder="Co-Pilot Quick-Bar: Describe an automation in plain English, or ask to modify this flow..."
                className="flex-1 bg-transparent text-xs outline-none placeholder:opacity-50"
              />
              <button
                type="submit"
                disabled={!copilotPrompt.trim() || copilotBuilding}
                className="flex items-center gap-1.5 px-3 py-1 rounded-lg text-[11px] font-semibold text-white cursor-pointer disabled:opacity-40 shrink-0"
                style={{ backgroundColor: "var(--accent)" }}
              >
                <Sparkles className={`w-3 h-3 ${copilotBuilding ? "animate-spin" : ""}`} />
                {copilotBuilding ? "Designing..." : "Draft Flow"}
              </button>
            </form>

            {copilotCard && (
              <div className="space-y-1">
                <div className="flex items-center justify-between text-[10.5px] opacity-70 font-mono">
                  <span>Co-Pilot ({copilotCard.engine})</span>
                  <button
                    type="button"
                    onClick={() => setCopilotCard(null)}
                    className="hover:opacity-100 opacity-70 cursor-pointer"
                  >
                    Dismiss
                  </button>
                </div>
                <AiActionCard
                  card={copilotCard.card}
                  onDismiss={() => setCopilotCard(null)}
                  onApplied={(saved) => {
                    setSelectedAutoId(saved.id);
                    setCopilotCard(null);
                  }}
                />
              </div>
            )}
          </div>

          {/* Center Builder + Right Inspector */}
          <div className="flex-1 flex min-h-0 overflow-hidden">
            {/* Center Builder Area */}
            <div className="flex-1 flex flex-col min-w-0 min-h-0 overflow-hidden">
              <div className="flex-1 min-h-0 overflow-hidden relative">
                {draft.builder_mode === "graph" ? (
                  <AutomationGraphCanvas
                    automation={draft}
                    selectedId={selectedNodeId}
                    highlightedNodeId={highlightedNodeId}
                    onSelect={setSelectedNodeId}
                    onMoveNode={(nodeId, x, y) =>
                      patchDraft((prev) => ({
                        ...prev,
                        nodes: prev.nodes.map((n) => (n.id === nodeId ? { ...n, x, y } : n)),
                      }))
                    }
                    onConnect={(from, to, branch) =>
                      patchDraft((prev) => {
                        const filtered = prev.edges.filter(
                          (e) =>
                            !(e.from === from && (e.condition_branch ?? null) === branch) &&
                            !(e.from === from && e.to === to)
                        );
                        return {
                          ...prev,
                          edges: [
                            ...filtered,
                            {
                              id: `edge-${Date.now()}-${Math.random().toString(36).slice(2, 5)}`,
                              from,
                              to,
                              condition_branch: branch,
                            },
                          ],
                        };
                      })
                    }
                    onDeleteEdge={(edgeId) =>
                      patchDraft((prev) => ({
                        ...prev,
                        edges: prev.edges.filter((e) => e.id !== edgeId),
                      }))
                    }
                    onDeleteNode={handleDeleteNode}
                    onAutoLayout={handleAutoLayout}
                    onOpenAddNode={() => setAddNodeOpen(true)}
                    latestStepLogs={latestStepLogs}
                  />
                ) : (
                  /* LINEAR SHORTCUTS PIPELINE BUILDER */
                  <div className="h-full overflow-y-auto px-6 py-6">
                    <div className="max-w-2xl mx-auto space-y-2">
                      {/* Description field */}
                      <input
                        value={draft.description}
                        onChange={(e) => patchDraft((p) => ({ ...p, description: e.target.value }))}
                        placeholder="Describe what this workflow automates..."
                        className="w-full bg-transparent text-xs opacity-70 outline-none mb-3 px-1"
                      />

                      {/* Trigger Card */}
                      {(() => {
                        const tMeta = getTriggerMeta(String(draft.trigger?.type ?? "manual"));
                        const sel = selectedNodeId === "__trigger__";
                        return (
                          <div
                            onClick={() => setSelectedNodeId("__trigger__")}
                            className="p-3.5 rounded-2xl border cursor-pointer transition-all"
                            style={{
                              backgroundColor: "var(--bg-surface)",
                              borderColor: sel ? tMeta.color : "var(--border-strong)",
                              boxShadow: sel ? `0 0 0 1px ${tMeta.color}` : undefined,
                            }}
                          >
                            <div className="flex items-center justify-between">
                              <div className="flex items-center gap-2.5">
                                <div
                                  className="w-8 h-8 rounded-xl flex items-center justify-center"
                                  style={{ backgroundColor: `${tMeta.color}20`, color: tMeta.color }}
                                >
                                  <Zap className="w-4 h-4" />
                                </div>
                                <div>
                                  <div className="text-[10px] font-mono uppercase opacity-60">
                                    WHEN · TRIGGER
                                  </div>
                                  <div className="text-xs font-semibold">{tMeta.label}</div>
                                </div>
                              </div>
                              <span
                                className="text-[10.5px] font-mono px-2 py-0.5 rounded-md"
                                style={{ backgroundColor: `${tMeta.color}18`, color: tMeta.color }}
                              >
                                {String(
                                  draft.trigger?.event ||
                                    draft.trigger?.cron ||
                                    draft.trigger?.path ||
                                    draft.trigger?.hotkey ||
                                    tMeta.shortLabel
                                )}
                              </span>
                            </div>
                          </div>
                        );
                      })()}

                      {/* Vertical Flow Steps */}
                      {draft.nodes.map((node, idx) => {
                        const meta = getNodeMeta(node.node_type);
                        const lane = getNodeLane(node.node_type);
                        const laneMeta = LANE_META[lane];
                        const lockedByStrict = draft.strict_local && lane === "external_cloud";
                        const sel = selectedNodeId === node.id;
                        const isHighlighted = highlightedNodeId === node.id;
                        const log = latestStepLogs[node.id];
                        return (
                          <React.Fragment key={node.id}>
                            <div className="flex justify-center py-0.5">
                              <div className="w-px h-5" style={{ backgroundColor: "var(--border-strong)" }} />
                            </div>
                            <div
                              onClick={() => setSelectedNodeId(node.id)}
                              className={`group p-3.5 rounded-2xl border cursor-pointer transition-all ${
                                isHighlighted ? "animate-pulse" : ""
                              }`}
                              style={{
                                backgroundColor: "var(--bg-surface)",
                                borderColor: lockedByStrict
                                  ? "#F43F5E"
                                  : isHighlighted
                                    ? "#F59E0B"
                                    : sel
                                      ? meta.color
                                      : "var(--border-subtle)",
                                borderStyle: lockedByStrict ? "dashed" : "solid",
                                boxShadow: isHighlighted
                                  ? "0 0 0 2px #F59E0B, 0 0 22px rgba(245,158,11,0.35)"
                                  : sel
                                    ? `0 0 0 1px ${meta.color}`
                                    : undefined,
                              }}
                            >
                              <div className="flex items-center justify-between gap-2">
                                <div className="flex items-center gap-2.5 min-w-0">
                                  <span
                                    className="w-7 h-7 rounded-xl flex items-center justify-center font-mono text-[11px] font-semibold shrink-0"
                                    style={{ backgroundColor: `${meta.color}22`, color: meta.color }}
                                  >
                                    {idx + 1}
                                  </span>
                                  <div className="min-w-0">
                                    <div className="flex items-center gap-1.5 flex-wrap">
                                      <span className="text-xs font-semibold truncate">{node.label}</span>
                                      <span
                                        className="text-[9px] font-mono font-semibold px-1.5 py-0.5 rounded shrink-0"
                                        style={{
                                          backgroundColor: lockedByStrict
                                            ? "rgba(244,63,94,0.18)"
                                            : laneMeta.bg,
                                          color: lockedByStrict ? "#FB7185" : laneMeta.color,
                                        }}
                                        title={
                                          lockedByStrict
                                            ? "Blocked by Strict Local / Offline Mode"
                                            : laneMeta.label
                                        }
                                      >
                                        {lockedByStrict ? "LOCKED · CLOUD" : laneMeta.short}
                                      </span>
                                      <span className="text-[10px] font-mono opacity-45">{node.id}</span>
                                    </div>
                                    <div className="text-[11px] opacity-55 truncate">{meta.label}</div>
                                  </div>
                                </div>

                                <div className="flex items-center gap-1 shrink-0">
                                  {log && (
                                    <span
                                      className="flex items-center gap-1 text-[10px] font-mono px-1.5 py-0.5 rounded-md mr-1"
                                      style={{
                                        backgroundColor:
                                          log.status === "failed"
                                            ? "rgba(244,63,94,0.18)"
                                            : log.status === "waiting_approval"
                                              ? "rgba(245,158,11,0.18)"
                                              : "rgba(16,185,129,0.16)",
                                        color:
                                          log.status === "failed"
                                            ? "#FB7185"
                                            : log.status === "waiting_approval"
                                              ? "#FBBF24"
                                              : "#34D399",
                                      }}
                                    >
                                      {log.status === "failed" ? (
                                        <XCircle className="w-3 h-3" />
                                      ) : log.status === "waiting_approval" ? (
                                        <Clock className="w-3 h-3" />
                                      ) : (
                                        <CheckCircle2 className="w-3 h-3" />
                                      )}
                                      {log.duration_ms}ms
                                    </span>
                                  )}
                                  <button
                                    onClick={(e) => {
                                      e.stopPropagation();
                                      handleMoveLinear(idx, -1);
                                    }}
                                    disabled={idx === 0}
                                    className="p-1 rounded hover:bg-white/10 disabled:opacity-25 cursor-pointer"
                                    title="Move step up"
                                  >
                                    <ArrowUp className="w-3.5 h-3.5" />
                                  </button>
                                  <button
                                    onClick={(e) => {
                                      e.stopPropagation();
                                      handleMoveLinear(idx, 1);
                                    }}
                                    disabled={idx === draft.nodes.length - 1}
                                    className="p-1 rounded hover:bg-white/10 disabled:opacity-25 cursor-pointer"
                                    title="Move step down"
                                  >
                                    <ArrowDown className="w-3.5 h-3.5" />
                                  </button>
                                  <button
                                    onClick={(e) => {
                                      e.stopPropagation();
                                      handleDeleteNode(node.id);
                                    }}
                                    className="p-1 rounded hover:bg-rose-500/20 hover:text-rose-400 cursor-pointer opacity-60 hover:opacity-100"
                                    title="Delete step"
                                  >
                                    <Trash2 className="w-3.5 h-3.5" />
                                  </button>
                                </div>
                              </div>
                            </div>
                          </React.Fragment>
                        );
                      })}

                      {/* Add Step Button */}
                      <div className="flex flex-col items-center pt-2">
                        <div className="w-px h-5" style={{ backgroundColor: "var(--border-strong)" }} />
                        <button
                          onClick={() => setAddNodeOpen(true)}
                          className="flex items-center gap-1.5 px-4 py-2 rounded-xl border border-dashed text-xs font-medium cursor-pointer hover:bg-white/5 transition-colors"
                          style={{ borderColor: "var(--accent-border)", color: "var(--accent-hover)" }}
                        >
                          <Plus className="w-4 h-4" />
                          Add Action, Local AI, MCP Tool, or Condition
                        </button>
                      </div>
                    </div>
                  </div>
                )}
              </div>

              {/* BOTTOM EXECUTION LOGS DRAWER */}
              <AnimatePresence initial={false}>
                {showLogs && (
                  <motion.div
                    initial={{ height: 0, opacity: 0 }}
                    animate={{ height: 260, opacity: 1 }}
                    exit={{ height: 0, opacity: 0 }}
                    transition={springs.panel}
                    className="shrink-0 border-t flex flex-col overflow-hidden"
                    style={{ backgroundColor: "var(--bg-rail)", borderColor: "var(--border-subtle)" }}
                  >
                    <div
                      className="px-3.5 py-2 border-b flex items-center justify-between shrink-0"
                      style={{ borderColor: "var(--border-subtle)" }}
                    >
                      <div className="flex items-center gap-2 text-xs font-semibold">
                        <History className="w-3.5 h-3.5" style={{ color: "var(--accent)" }} />
                        Execution History ({currentRuns.length})
                      </div>
                      <div className="flex items-center gap-2">
                        {currentRuns.length > 0 && (
                          <button
                            onClick={async () => {
                              await api.clearAutomationRuns(draft.id);
                              await refreshAutomations();
                            }}
                            className="text-[10.5px] font-mono opacity-60 hover:opacity-100 cursor-pointer"
                          >
                            Clear Logs
                          </button>
                        )}
                        <button
                          onClick={() => setShowLogs(false)}
                          className="p-1 rounded hover:bg-white/10 cursor-pointer"
                        >
                          <X className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </div>

                    <div className="flex-1 overflow-y-auto p-2.5 space-y-1.5">
                      {currentRuns.length === 0 ? (
                        <div className="h-full flex items-center justify-center text-xs opacity-50">
                          No runs recorded yet. Click Dry-Run or Run to test this workflow live.
                        </div>
                      ) : (
                        currentRuns.map((run: AutomationRun) => {
                          const open = expandedRunId === run.id;
                          return (
                            <div
                              key={run.id}
                              className="rounded-xl border overflow-hidden"
                              style={{
                                backgroundColor: "var(--bg-surface)",
                                borderColor: "var(--border-subtle)",
                              }}
                            >
                              <button
                                onClick={() => setExpandedRunId(open ? null : run.id)}
                                className="w-full px-3 py-2 flex items-center justify-between gap-2 text-left cursor-pointer hover:bg-white/5"
                              >
                                <div className="flex items-center gap-2 min-w-0">
                                  {open ? (
                                    <ChevronDown className="w-3.5 h-3.5 opacity-60" />
                                  ) : (
                                    <ChevronRight className="w-3.5 h-3.5 opacity-60" />
                                  )}
                                  <span
                                    className="text-[10px] font-mono uppercase font-semibold px-1.5 py-0.5 rounded"
                                    style={{
                                      backgroundColor:
                                        run.status === "failed"
                                          ? "rgba(244,63,94,0.18)"
                                          : run.status === "waiting_approval"
                                            ? "rgba(245,158,11,0.18)"
                                            : run.status === "dry_run"
                                              ? "rgba(34,211,238,0.18)"
                                              : "rgba(16,185,129,0.18)",
                                      color:
                                        run.status === "failed"
                                          ? "#FB7185"
                                          : run.status === "waiting_approval"
                                            ? "#FBBF24"
                                            : run.status === "dry_run"
                                              ? "#67E8F9"
                                              : "#34D399",
                                    }}
                                  >
                                    {run.status}
                                  </span>
                                  <span className="font-mono text-[11px] opacity-80 truncate">
                                    {run.id}
                                  </span>
                                  <span className="text-[10.5px] opacity-55">
                                    {run.steps_log.length} steps
                                  </span>
                                  {run.error_message && (
                                    <span className="text-[11px] text-rose-400 truncate">
                                      · {run.error_message}
                                    </span>
                                  )}
                                </div>
                                <div className="flex items-center gap-2 font-mono text-[10.5px] opacity-60 shrink-0">
                                  <span>{run.duration_ms}ms</span>
                                  <span>{new Date(run.started_at).toLocaleTimeString()}</span>
                                </div>
                              </button>

                              {open && (
                                <div
                                  className="px-3 pb-3 pt-1 border-t space-y-2"
                                  style={{ borderColor: "var(--border-subtle)" }}
                                >
                                  {run.steps_log.map((st, i) => (
                                    <div
                                      key={`${run.id}-${st.node_id}-${i}`}
                                      className="p-2 rounded-lg border text-[11px] space-y-1"
                                      style={{
                                        backgroundColor: "var(--bg-canvas)",
                                        borderColor: "var(--border-subtle)",
                                      }}
                                    >
                                      <div className="flex items-center justify-between font-mono text-[10.5px]">
                                        <span className="font-semibold flex items-center gap-1.5">
                                          <span>
                                            {i + 1}. {st.label} ({st.node_id})
                                          </span>
                                          {(() => {
                                            const lKey = (
                                              st.lane in LANE_META ? st.lane : "native_local"
                                            ) as AutomationLane;
                                            const lm = LANE_META[lKey];
                                            return (
                                              <span
                                                className="text-[9px] px-1.5 py-0.5 rounded"
                                                style={{ backgroundColor: lm.bg, color: lm.color }}
                                              >
                                                {lm.short}
                                              </span>
                                            );
                                          })()}
                                        </span>
                                        <span className="opacity-65">
                                          {st.status} · {st.duration_ms}ms
                                        </span>
                                      </div>
                                      {st.error && (
                                        <div className="text-rose-400 font-mono text-[10.5px]">
                                          Error: {st.error}
                                        </div>
                                      )}
                                      <pre className="text-[10px] font-mono opacity-75 overflow-x-auto max-h-28 whitespace-pre-wrap">
                                        {JSON.stringify(st.output, null, 2)}
                                      </pre>
                                    </div>
                                  ))}
                                </div>
                              )}
                            </div>
                          );
                        })
                      )}
                    </div>
                  </motion.div>
                )}
              </AnimatePresence>
            </div>

            {/* RIGHT INSPECTOR */}
            <aside
              className="w-[410px] max-w-[44vw] shrink-0 border-l overflow-hidden"
              style={{ backgroundColor: "var(--bg-rail)", borderColor: "var(--border-subtle)" }}
            >
              <AutomationInspector
                automation={draft}
                selectedId={selectedNodeId}
                webhookBaseUrl={webhookBaseUrl}
                storyboards={storyboards}
                socialAccounts={socialAccounts}
                mcpServers={mcpServers}
                mcpTools={mcpTools}
                onChangeTrigger={(nextTrigger) =>
                  patchDraft((p) => ({ ...p, trigger: nextTrigger }))
                }
                onChangeNode={(nodeId, patch) =>
                  patchDraft((p) => ({
                    ...p,
                    nodes: p.nodes.map((n) => (n.id === nodeId ? { ...n, ...patch } : n)),
                  }))
                }
                onDeleteNode={handleDeleteNode}
                onToast={pushToast}
              />
            </aside>
          </div>
        </div>
      )}

      {/* ADD NODE CATALOG MODAL */}
      <AnimatePresence>
        {addNodeOpen && (
          <motion.div
            variants={backdropVariants}
            initial="initial"
            animate="animate"
            exit="exit"
            onClick={() => setAddNodeOpen(false)}
            className="fixed inset-0 z-50 flex items-center justify-center p-4"
            style={{ backgroundColor: "rgba(0,0,0,0.58)", backdropFilter: "blur(6px)" }}
          >
            <motion.div
              variants={modalVariants}
              initial="initial"
              animate="animate"
              exit="exit"
              onClick={(e) => e.stopPropagation()}
              className="w-full max-w-2xl max-h-[80vh] rounded-2xl border flex flex-col overflow-hidden aurora-rim"
              style={{ backgroundColor: "var(--bg-elevated)", borderColor: "var(--border-strong)" }}
            >
              <div
                className="px-4 py-3 border-b flex items-center justify-between"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                <div className="flex items-center gap-2 text-sm font-semibold">
                  <Sparkles className="w-4 h-4" style={{ color: "var(--accent)" }} />
                  Add Workflow Step (3 Isolated Execution Lanes)
                </div>
                <button onClick={() => setAddNodeOpen(false)} className="p-1 rounded hover:bg-white/10 cursor-pointer">
                  <X className="w-4 h-4" />
                </button>
              </div>
              <div className="flex-1 overflow-y-auto p-4 space-y-4">
                {CATEGORIES.map((cat) => (
                  <div key={cat} className="space-y-2">
                    <div className="text-[10.5px] font-semibold uppercase tracking-wider opacity-55">
                      {cat}
                    </div>
                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                      {NODE_CATALOG.filter((n) => n.category === cat).map((item) => {
                        const lm = LANE_META[item.lane];
                        const blocked = Boolean(draft?.strict_local && item.lane === "external_cloud");
                        return (
                          <button
                            key={item.type}
                            disabled={blocked}
                            onClick={() => handleAddNode(item.type)}
                            className="text-left p-3 rounded-xl border transition-all cursor-pointer hover:brightness-110 disabled:opacity-45 disabled:cursor-not-allowed"
                            style={{
                              backgroundColor: "var(--bg-surface)",
                              borderColor: blocked ? "rgba(244,63,94,0.35)" : "var(--border-subtle)",
                            }}
                          >
                            <div className="flex items-center justify-between gap-2">
                              <div className="flex items-center gap-2 min-w-0">
                                <span
                                  className="w-2.5 h-2.5 rounded-full shrink-0"
                                  style={{ backgroundColor: item.color }}
                                />
                                <span className="text-xs font-semibold truncate">{item.label}</span>
                              </div>
                              <span
                                className="text-[9px] font-mono font-semibold px-1.5 py-0.5 rounded shrink-0"
                                style={{
                                  backgroundColor: blocked ? "rgba(244,63,94,0.16)" : lm.bg,
                                  color: blocked ? "#FB7185" : lm.color,
                                }}
                              >
                                {blocked ? "LOCKED" : lm.short}
                              </span>
                            </div>
                            <p className="text-[11px] opacity-60 mt-1 leading-snug">
                              {blocked
                                ? "Disabled while Strict Local / Offline Mode is enabled on this workflow."
                                : item.description}
                            </p>
                          </button>
                        );
                      })}
                    </div>
                  </div>
                ))}
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* ONE-CLICK TEMPLATES GALLERY MODAL */}
      <AnimatePresence>
        {templatesOpen && (
          <motion.div
            variants={backdropVariants}
            initial="initial"
            animate="animate"
            exit="exit"
            onClick={() => setTemplatesOpen(false)}
            className="fixed inset-0 z-50 flex items-center justify-center p-4"
            style={{ backgroundColor: "rgba(0,0,0,0.58)", backdropFilter: "blur(6px)" }}
          >
            <motion.div
              variants={modalVariants}
              initial="initial"
              animate="animate"
              exit="exit"
              onClick={(e) => e.stopPropagation()}
              className="w-full max-w-2xl rounded-2xl border flex flex-col overflow-hidden aurora-rim"
              style={{ backgroundColor: "var(--bg-elevated)", borderColor: "var(--border-strong)" }}
            >
              <div
                className="px-4 py-3 border-b flex items-center justify-between"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                <div className="flex items-center gap-2 text-sm font-semibold">
                  <Workflow className="w-4 h-4" style={{ color: "var(--accent)" }} />
                  One-Click Workflow Templates
                </div>
                <button onClick={() => setTemplatesOpen(false)} className="p-1 rounded hover:bg-white/10 cursor-pointer">
                  <X className="w-4 h-4" />
                </button>
              </div>
              <div className="p-4 grid grid-cols-1 sm:grid-cols-2 gap-3 max-h-[75vh] overflow-y-auto">
                {AUTOMATION_TEMPLATES.map((tpl, idx) => (
                  <div
                    key={tpl.key}
                    className="p-3.5 rounded-xl border flex flex-col justify-between gap-3"
                    style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                  >
                    <div className="space-y-1.5">
                      <div className="flex items-center justify-between gap-2">
                        <span
                          className="text-[10px] font-mono px-1.5 py-0.5 rounded"
                          style={{
                            backgroundColor: `${tpl.input.color ?? "#6366F1"}22`,
                            color: tpl.input.color ?? "#6366F1",
                          }}
                        >
                          {tpl.tag} · {tpl.input.nodes.length} steps
                        </span>
                        <span className="text-[10px] font-mono opacity-55">
                          {tpl.input.builder_mode}
                        </span>
                      </div>
                      <h3 className="text-xs font-semibold">{tpl.input.name}</h3>
                      <p className="text-[11px] opacity-65 leading-snug">{tpl.input.description}</p>
                    </div>
                    <button
                      onClick={() => void handleInstallTemplate(idx)}
                      className="w-full py-1.5 rounded-lg text-xs font-semibold text-white cursor-pointer hover:brightness-110"
                      style={{ backgroundColor: "var(--accent)" }}
                    >
                      Use Template
                    </button>
                  </div>
                ))}
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
};
