import React, { useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  Activity,
  ArrowRight,
  Cpu,
  Dna,
  Lock,
  Maximize2,
  Minimize2,
  Plus,
  Sparkles,
  Workflow,
  X,
} from "lucide-react";
import { chamberForSection, resolveVisibleChambers } from "../../lib/chambers";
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
      onClick={() => setSection("darwin")}
      className="hidden md:flex items-center gap-2.5 px-2.5 h-5 rounded-md font-mono text-[10px] cursor-pointer hover:bg-white/5 transition-colors"
      style={{ color: "var(--text-muted)" }}
      title={`Open DARWIN Cockpit | Rust Core: ${metrics.app_ram_mb} MB | WebViews (${metrics.active_webviews} live, ${metrics.sleeping_webviews} sleeping): ${metrics.webview_ram_mb} MB | CPU: ${metrics.cpu_percent}%`}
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
    setSection,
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
    workflowRig,
    workflowPresets,
    applyWorkflowPreset,
  } = usePulse();

  const [savingPreset, setSavingPreset] = useState(false);
  const [presetName, setPresetName] = useState("");
  const activeChamber = chamberForSection(section);
  const visibleChambers = resolveVisibleChambers(workflowRig);
  const lockedIds = new Set(
    (workflowRig?.nodes ?? []).filter((n) => n.status === "locked").map((n) => n.id)
  );

  return (
    <footer
      className="h-8 shrink-0 px-3 flex items-center justify-between gap-3 select-none border-t relative"
      style={{
        backgroundColor: "var(--bg-shell)",
        borderColor: "rgba(34, 211, 238, 0.16)",
      }}
      aria-label="Workspace presets, DARWIN conduit nexus, and system telemetry"
    >
      {/* Left: Compact Workflow Rig & Preset Selector (zero overflow on 1080p+) */}
      <div className="flex items-center gap-1 min-w-0 max-w-[38%] overflow-x-auto no-scrollbar">
        <button
          type="button"
          onClick={() => setSection("rig")}
          className="text-[10px] font-semibold uppercase tracking-wider flex items-center gap-1 shrink-0 mr-0.5 px-2 h-5 rounded-md hover:bg-cyan-500/15 cursor-pointer transition-colors border"
          style={{
            color: section === "rig" ? "#67E8F9" : "var(--text-secondary)",
            backgroundColor: section === "rig" ? "rgba(34,211,238,0.16)" : "rgba(34,211,238,0.06)",
            borderColor: section === "rig" ? "rgba(34,211,238,0.5)" : "rgba(34,211,238,0.18)",
          }}
          title="Open Modular Workflow Rig Canvas (Dock, Lock, Detach Nodes & 7 Presets)"
        >
          <Workflow className="w-2.5 h-2.5 text-cyan-400" />
          <span className="hidden sm:inline">Rig</span>
        </button>

        {workflowPresets.slice(0, 3).map((p) => {
          const isAct = workflowRig?.active_preset_id === p.id;
          return (
            <button
              key={p.id}
              type="button"
              onClick={() => void applyWorkflowPreset(p.id, true)}
              className="relative flex items-center gap-1.5 px-2 h-5 rounded-md text-[10px] font-medium cursor-pointer transition-colors shrink-0 hover:text-[var(--text-primary)]"
              style={{
                backgroundColor: isAct ? `${p.color}22` : "transparent",
                color: isAct ? "var(--text-primary)" : "var(--text-muted)",
                boxShadow: isAct ? `inset 0 0 0 1px ${p.color}66` : "none",
              }}
              title={`${p.name} — ${p.tagline}`}
            >
              <span
                className="w-1.5 h-1.5 rounded-full shrink-0"
                style={{ backgroundColor: p.color }}
              />
              <span className="truncate max-w-[92px]">{p.name}</span>
            </button>
          );
        })}

        {workspacePresets.slice(0, 1).map((p) => {
          const isAct = activePresetId === p.id;
          return (
            <button
              key={p.id}
              type="button"
              onClick={() => void applyPreset(p)}
              className="hidden 2xl:flex relative items-center gap-1.5 px-2 h-5 rounded-md text-[10px] font-medium cursor-pointer transition-colors shrink-0 hover:text-[var(--text-primary)]"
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
              <span className="truncate max-w-[84px]">{p.name}</span>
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

      {/* Center: Live Connected Conduit Chain (DARWIN Heart <-> All Chambers) + Flow Thread + Telemetry */}
      <div className="flex items-center gap-2 min-w-0">
        {!flowThread && (
          <nav
            className="hidden xl:flex items-center shrink-0"
            aria-label="Connected DARWIN chamber circuit"
          >
            {visibleChambers.map((ch, idx) => {
              const isAct = activeChamber === ch.id;
              const isHeart = ch.id === "darwin";
              const isLocked = lockedIds.has(ch.id);
              return (
                <React.Fragment key={ch.id}>
                  {idx > 0 && (
                    <svg
                      width="18"
                      height="10"
                      viewBox="0 0 18 10"
                      className="shrink-0 pointer-events-none"
                      aria-hidden="true"
                    >
                      <line
                        x1="0"
                        y1="5"
                        x2="18"
                        y2="5"
                        stroke="rgba(34,211,238,0.22)"
                        strokeWidth="1.2"
                      />
                      <line
                        x1="0"
                        y1="5"
                        x2="18"
                        y2="5"
                        stroke="#22D3EE"
                        strokeWidth="1.3"
                        className={isAct || activeChamber === "darwin" ? "conduit-stream-fast" : "conduit-stream-slow"}
                      />
                    </svg>
                  )}
                  <button
                    type="button"
                    onClick={() => setSection(ch.defaultSection)}
                    className="inline-flex items-center gap-1 px-2 h-5 rounded-full border text-[10px] font-medium cursor-pointer transition-all hover:text-[var(--text-primary)]"
                    style={{
                      backgroundColor: isAct
                        ? "rgba(34, 211, 238, 0.16)"
                        : isHeart
                          ? "rgba(16, 185, 129, 0.1)"
                          : "transparent",
                      borderColor: isAct
                        ? "rgba(34, 211, 238, 0.55)"
                        : isHeart
                          ? "rgba(34, 211, 238, 0.3)"
                          : "rgba(34, 211, 238, 0.12)",
                      color: isAct ? "#ECFEFF" : isHeart ? "#67E8F9" : "var(--text-muted)",
                      boxShadow: isAct ? "0 0 10px rgba(34,211,238,0.25)" : "none",
                    }}
                    title={`Jump to ${ch.label} — ${ch.tagline}`}
                  >
                    {isHeart ? (
                      <Dna className="w-2.5 h-2.5 text-cyan-300" />
                    ) : (
                      <span
                        className="w-1.5 h-1.5 rounded-full"
                        style={{
                          backgroundColor: isAct ? ch.accent : "rgba(138,184,199,0.45)",
                          boxShadow: isAct ? `0 0 6px ${ch.accent}` : "none",
                        }}
                      />
                    )}
                    <span>{ch.label}</span>
                    {isLocked && <Lock className="w-2.5 h-2.5 text-cyan-300 opacity-80" />}
                  </button>
                </React.Fragment>
              );
            })}
          </nav>
        )}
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
