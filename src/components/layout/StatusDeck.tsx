import React, { useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  Activity,
  ArrowRight,
  Cpu,
  Maximize2,
  Minimize2,
  Plus,
  Sparkles,
  X,
} from "lucide-react";
import { springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { usePulse, useTelemetry } from "../../store/PulseContext";

const StatusTelemetryChip: React.FC = () => {
  const metrics = useTelemetry();
  const { setSection, localLlmStatus } = usePulse();
  if (!metrics) return null;

  const gpuReady = localLlmStatus?.state === "ready";
  return (
    <button
      type="button"
      onClick={() => setSection("local_ai")}
      className="hidden md:flex items-center gap-2.5 px-2.5 h-5 rounded-md font-mono text-[10px] cursor-pointer hover:bg-white/5 transition-colors"
      style={{ color: "var(--text-muted)" }}
      title={`Open Neural Cockpit | Rust Core: ${metrics.app_ram_mb} MB | WebViews (${metrics.active_webviews} live, ${metrics.sleeping_webviews} sleeping): ${metrics.webview_ram_mb} MB | CPU: ${metrics.cpu_percent}%`}
    >
      <span className="flex items-center gap-1">
        <Activity className="w-2.5 h-2.5 text-emerald-400" />
        <span style={{ color: "var(--text-secondary)" }}>
          {metrics.app_ram_mb.toFixed(0)} MB
        </span>
      </span>
      <span className="opacity-30">·</span>
      <span className="flex items-center gap-1">
        <Cpu className="w-2.5 h-2.5" style={{ color: "var(--accent)" }} />
        <span>{metrics.cpu_percent.toFixed(0)}%</span>
      </span>
      <span className="opacity-30">·</span>
      <span>
        {metrics.active_webviews}w / {metrics.connected_mcp_servers}m
      </span>
      {gpuReady && (
        <>
          <span className="opacity-30">·</span>
          <span className="text-emerald-400">
            GPU {localLlmStatus?.active_model_name?.split(" ")[0] ?? "LIVE"}
          </span>
        </>
      )}
    </button>
  );
};

export const StatusDeck: React.FC = () => {
  const {
    section,
    activeSocialId,
    splitViewMode,
    activeBoardId,
    focusShield,
    workspacePresets,
    activePresetId,
    applyPreset,
    refreshStudio,
    pushToast,
    sidebarCollapsed,
    setSidebarCollapsed,
    flowThread,
    dismissFlowThread,
  } = usePulse();

  const [savingPreset, setSavingPreset] = useState(false);
  const [presetName, setPresetName] = useState("");

  return (
    <footer
      className="h-8 shrink-0 px-3 flex items-center justify-between gap-3 select-none border-t"
      style={{
        backgroundColor: "var(--bg-shell)",
        borderColor: "var(--border-subtle)",
      }}
      aria-label="Workspace presets and system telemetry"
    >
      {/* Left: Workspace Presets Strip */}
      <div className="flex items-center gap-1.5 min-w-0 overflow-x-auto">
        <span
          className="text-[10px] font-semibold uppercase tracking-wider flex items-center gap-1 shrink-0 mr-0.5"
          style={{ color: "var(--text-muted)" }}
        >
          <Sparkles className="w-2.5 h-2.5 text-amber-400" />
          <span className="hidden sm:inline">Presets</span>
        </span>

        {workspacePresets.map((p) => {
          const isAct = activePresetId === p.id;
          return (
            <button
              key={p.id}
              type="button"
              onClick={() => void applyPreset(p)}
              className="relative flex items-center gap-1.5 px-2 h-5 rounded-md text-[10.5px] font-medium cursor-pointer transition-colors shrink-0 hover:text-[var(--text-primary)]"
              style={{
                backgroundColor: isAct ? `${p.color}22` : "transparent",
                color: isAct ? "var(--text-primary)" : "var(--text-muted)",
                boxShadow: isAct ? `inset 0 0 0 1px ${p.color}66` : "none",
              }}
              title={p.description}
            >
              <span
                className="w-1.5 h-1.5 rounded-full shrink-0"
                style={{ backgroundColor: p.color }}
              />
              <span className="truncate max-w-[100px]">{p.name}</span>
            </button>
          );
        })}

        <AnimatePresence initial={false}>
          {savingPreset ? (
            <motion.form
              key="save-preset-inline"
              initial={{ opacity: 0, width: 0 }}
              animate={{ opacity: 1, width: "auto" }}
              exit={{ opacity: 0, width: 0 }}
              transition={springs.snappy}
              onSubmit={async (e) => {
                e.preventDefault();
                if (!presetName.trim()) return;
                await api.upsertWorkspacePreset({
                  name: presetName.trim(),
                  color: "#06B6D4",
                  target_section: section,
                  social_account_id: activeSocialId,
                  split_view_mode: splitViewMode,
                  storyboard_id: activeBoardId,
                  focus_shield: focusShield,
                });
                await refreshStudio();
                setPresetName("");
                setSavingPreset(false);
                pushToast("Saved custom workspace preset", "success");
              }}
              className="flex items-center gap-1 overflow-hidden shrink-0"
            >
              <input
                autoFocus
                value={presetName}
                onChange={(e) => setPresetName(e.target.value)}
                placeholder="Preset name..."
                className="w-28 h-5 px-2 rounded border text-[10.5px] outline-none"
                style={{
                  backgroundColor: "var(--bg-surface)",
                  borderColor: "var(--accent-border)",
                }}
              />
              <button
                type="submit"
                className="px-2 h-5 rounded text-[10px] font-semibold text-white cursor-pointer"
                style={{ backgroundColor: "var(--accent)" }}
              >
                Save
              </button>
              <button
                type="button"
                onClick={() => setSavingPreset(false)}
                className="p-0.5 rounded hover:bg-white/10 cursor-pointer"
                style={{ color: "var(--text-muted)" }}
                aria-label="Cancel preset creation"
              >
                <X className="w-3 h-3" />
              </button>
            </motion.form>
          ) : (
            <button
              key="add-preset-btn"
              type="button"
              onClick={() => setSavingPreset(true)}
              className="w-5 h-5 rounded-md flex items-center justify-center hover:bg-white/10 cursor-pointer transition-colors shrink-0"
              style={{ color: "var(--text-muted)" }}
              title="Save current layout as Workspace Preset"
              aria-label="Save current layout as Workspace Preset"
            >
              <Plus className="w-3 h-3" />
            </button>
          )}
        </AnimatePresence>
      </div>

      {/* Center: Contextual Continue-Flow Pill (when active) + Quiet Hardware Telemetry */}
      <div className="flex items-center gap-2 min-w-0">
        <AnimatePresence mode="wait">
          {flowThread && (
            <motion.div
              key={flowThread.id}
              initial={{ opacity: 0, y: 4, scale: 0.96 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: 4, scale: 0.96 }}
              transition={springs.snappy}
              className="flex items-center gap-1.5 pl-2 pr-1 h-5 rounded-md border text-[10.5px] shrink-0"
              style={{
                backgroundColor: `${flowThread.accent}18`,
                borderColor: `${flowThread.accent}55`,
              }}
            >
              <span
                className="w-1.5 h-1.5 rounded-full shrink-0"
                style={{ backgroundColor: flowThread.accent }}
              />
              <span className="truncate max-w-[140px]" style={{ color: "var(--text-secondary)" }}>
                {flowThread.label}
              </span>
              <button
                type="button"
                onClick={() => flowThread.run()}
                className="inline-flex items-center gap-0.5 font-semibold px-1.5 rounded cursor-pointer hover:brightness-125 transition-all"
                style={{ color: flowThread.accent }}
              >
                <span>{flowThread.actionLabel.replace(/\s*→\s*$/, "")}</span>
                <ArrowRight className="w-2.5 h-2.5" />
              </button>
              <button
                type="button"
                onClick={dismissFlowThread}
                className="p-0.5 opacity-55 hover:opacity-100 cursor-pointer"
                aria-label="Dismiss flow suggestion"
              >
                <X className="w-2.5 h-2.5" />
              </button>
            </motion.div>
          )}
        </AnimatePresence>
        <StatusTelemetryChip />
      </div>

      {/* Right: Zen Stage Focus Toggle */}
      <div className="flex items-center gap-1.5 shrink-0">
        <button
          type="button"
          onClick={() => setSidebarCollapsed(!sidebarCollapsed)}
          className="flex items-center gap-1.5 px-2 h-5 rounded-md text-[10.5px] font-medium cursor-pointer hover:bg-white/5 transition-colors"
          style={{
            color: sidebarCollapsed ? "var(--accent-hover)" : "var(--text-muted)",
            backgroundColor: sidebarCollapsed ? "var(--accent-soft)" : "transparent",
          }}
          title="Toggle Zen Stage — fold or expand context sidebar (Ctrl+\)"
        >
          {sidebarCollapsed ? (
            <Minimize2 className="w-2.5 h-2.5" />
          ) : (
            <Maximize2 className="w-2.5 h-2.5" />
          )}
          <span className="hidden sm:inline">
            {sidebarCollapsed ? "Zen Stage" : "Stage"}
          </span>
          <kbd className="hidden lg:inline font-mono text-[9.5px] opacity-65">Ctrl+\</kbd>
        </button>
      </div>
    </footer>
  );
};
