import React, { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { Check, ChevronDown, Mic, RefreshCw, Sliders } from "lucide-react";
import { springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { useDarwinChat } from "../../store/DarwinChatContext";
import { usePulse } from "../../store/PulseContext";
import type { VoiceInputDeviceInfo } from "../../types";

interface MicSelectorPopoverProps {
  /** Which direction the popover menu opens relative to the trigger button. */
  placement?: "up" | "down";
  /** Horizontal alignment of the popover relative to the trigger button. */
  align?: "left" | "right";
  /** Compact icon+chevron button (ideal for tight bars) vs labeled pill. */
  compact?: boolean;
  /** Unique key used to pause native Social/Browser WebView2 overlays while open. */
  overlayKey?: string;
}

function shortenMicName(name: string | null | undefined): string {
  if (!name || !name.trim()) return "Default Mic";
  const cleaned = name
    .replace(/^Microphone\s*\((.+)\)$/i, "$1")
    .replace(/^Headset Microphone\s*\((.+)\)$/i, "$1")
    .trim();
  return cleaned.length > 22 ? `${cleaned.slice(0, 20)}…` : cleaned;
}

export const MicSelectorPopover: React.FC<MicSelectorPopoverProps> = ({
  placement = "up",
  align = "right",
  compact = false,
  overlayKey = "mic-selector",
}) => {
  const { voiceStatus, setVoiceStatus } = useDarwinChat();
  const { pushToast, setSettingsOpen, setTransientOverlayOpen } = usePulse();

  const [open, setOpen] = useState(false);
  const [devices, setDevices] = useState<VoiceInputDeviceInfo[]>([]);
  const [loading, setLoading] = useState(false);
  const [switching, setSwitching] = useState(false);
  const wrapRef = useRef<HTMLDivElement>(null);

  const activeDeviceName = voiceStatus?.config.input_device ?? null;

  const loadDevices = useCallback(async () => {
    setLoading(true);
    try {
      const list = await api.voiceListInputDevices();
      setDevices(list);
    } catch {
      setDevices([]);
    } finally {
      setLoading(false);
    }
  }, []);

  // Ensure native WebView2 (Social / Browser) yields cleanly while the dropdown is open
  useEffect(() => {
    setTransientOverlayOpen(overlayKey, open);
    return () => setTransientOverlayOpen(overlayKey, false);
  }, [open, overlayKey, setTransientOverlayOpen]);

  useEffect(() => {
    if (!open) return;
    void loadDevices();
    const onPointerDown = (e: MouseEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open, loadDevices]);

  const handleSelectDevice = async (deviceName: string | null) => {
    if (switching) return;
    setSwitching(true);
    try {
      const status = voiceStatus ?? (await api.voiceGetStatus());
      const updated = await api.voiceUpdateConfig({
        ...status.config,
        input_device: deviceName,
      });
      setVoiceStatus(updated);
      pushToast(
        deviceName
          ? `Microphone switched → ${shortenMicName(deviceName)}`
          : "Microphone set to System Default",
        "success"
      );
      setOpen(false);
    } catch (err) {
      pushToast(`Could not switch microphone: ${String(err)}`, "error");
    } finally {
      setSwitching(false);
    }
  };

  const openMicSettings = () => {
    setOpen(false);
    setSettingsOpen(true);
    window.setTimeout(() => {
      window.dispatchEvent(new CustomEvent("pulse:open-settings-tab", { detail: { tab: "ai" } }));
    }, 30);
  };

  const defaultDev = devices.find((d) => d.is_default);

  return (
    <div ref={wrapRef} className="relative inline-flex items-center">
      <button
        type="button"
        onClick={(e) => {
          e.stopPropagation();
          setOpen((v) => !v);
        }}
        className={
          compact
            ? "h-7 px-1.5 rounded-xl border flex items-center gap-0.5 text-[10px] font-medium cursor-pointer transition-all hover:bg-white/10"
            : "h-6 px-2 rounded-lg border flex items-center gap-1 text-[10px] font-medium cursor-pointer transition-all hover:bg-white/10 max-w-[140px]"
        }
        style={{
          color: open || activeDeviceName ? "#67E8F9" : "#94A3B8",
          backgroundColor: open ? "rgba(34,211,238,0.16)" : "rgba(15,23,42,0.45)",
          borderColor: open
            ? "rgba(34,211,238,0.55)"
            : activeDeviceName
              ? "rgba(34,211,238,0.32)"
              : "rgba(148,163,184,0.22)",
        }}
        title={
          activeDeviceName
            ? `Active microphone: ${activeDeviceName} — click to switch`
            : "Select microphone input device"
        }
        aria-label="Select microphone"
      >
        <Mic className="w-3 h-3 shrink-0" />
        {!compact && <span className="truncate">{shortenMicName(activeDeviceName)}</span>}
        <ChevronDown
          className={`w-2.5 h-2.5 shrink-0 transition-transform ${open ? "rotate-180" : ""}`}
        />
      </button>

      <AnimatePresence>
        {open && (
          <motion.div
            initial={{ opacity: 0, y: placement === "up" ? 6 : -6, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: placement === "up" ? 4 : -4, scale: 0.96 }}
            transition={springs.snappy}
            onClick={(e) => e.stopPropagation()}
            className={`absolute z-[90] w-[280px] rounded-2xl border backdrop-blur-2xl shadow-2xl overflow-hidden ${
              placement === "up" ? "bottom-full mb-2" : "top-full mt-2"
            } ${align === "right" ? "right-0" : "left-0"}`}
            style={{
              backgroundColor: "rgba(6, 12, 24, 0.97)",
              borderColor: "rgba(34, 211, 238, 0.34)",
              boxShadow: "0 18px 46px rgba(0, 0, 0, 0.72), 0 0 24px rgba(34, 211, 238, 0.14)",
            }}
          >
            {/* Header */}
            <div
              className="px-3 py-2 border-b flex items-center justify-between gap-2"
              style={{ borderColor: "rgba(148,163,184,0.14)" }}
            >
              <div className="flex items-center gap-1.5 text-[11px] font-semibold text-cyan-100">
                <Mic className="w-3.5 h-3.5 text-cyan-400" />
                <span>Select Microphone</span>
              </div>
              <button
                type="button"
                disabled={loading}
                onClick={() => void loadDevices()}
                className="p-1 rounded-lg hover:bg-white/10 text-slate-400 hover:text-cyan-300 cursor-pointer disabled:opacity-40"
                title="Refresh connected microphones"
              >
                <RefreshCw className={`w-3 h-3 ${loading ? "animate-spin" : ""}`} />
              </button>
            </div>

            {/* Device List */}
            <div className="max-h-[240px] overflow-y-auto p-1.5 space-y-1">
              {/* System Default option */}
              <button
                type="button"
                disabled={switching}
                onClick={() => void handleSelectDevice(null)}
                className="w-full px-2.5 py-2 rounded-xl text-left flex items-center justify-between gap-2 transition-colors cursor-pointer hover:bg-white/8 disabled:opacity-50"
                style={{
                  backgroundColor: !activeDeviceName ? "rgba(34,211,238,0.14)" : "transparent",
                  border: !activeDeviceName
                    ? "1px solid rgba(34,211,238,0.34)"
                    : "1px solid transparent",
                }}
              >
                <div className="min-w-0">
                  <div className="text-[11.5px] font-medium text-slate-100 truncate">
                    System Default Microphone
                  </div>
                  <div className="text-[10px] text-slate-400 truncate">
                    {defaultDev ? defaultDev.name : "Follows Windows default capture device"}
                  </div>
                </div>
                {!activeDeviceName && <Check className="w-3.5 h-3.5 text-cyan-300 shrink-0" />}
              </button>

              {devices.length === 0 && !loading && (
                <div className="px-3 py-3 text-[11px] text-slate-400 text-center">
                  No microphones detected. Plug in a mic and click Refresh.
                </div>
              )}

              {devices.map((dev) => {
                const selected = activeDeviceName === dev.name;
                return (
                  <button
                    key={dev.name}
                    type="button"
                    disabled={switching}
                    onClick={() => void handleSelectDevice(dev.name)}
                    className="w-full px-2.5 py-2 rounded-xl text-left flex items-center justify-between gap-2 transition-colors cursor-pointer hover:bg-white/8 disabled:opacity-50"
                    style={{
                      backgroundColor: selected ? "rgba(34,211,238,0.14)" : "transparent",
                      border: selected
                        ? "1px solid rgba(34,211,238,0.34)"
                        : "1px solid transparent",
                    }}
                  >
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5">
                        <span className="text-[11.5px] font-medium text-slate-100 truncate">
                          {dev.name}
                        </span>
                        {dev.is_default && (
                          <span className="px-1.5 py-0.2 rounded text-[9px] font-mono bg-emerald-500/15 text-emerald-300 border border-emerald-500/25 shrink-0">
                            DEFAULT
                          </span>
                        )}
                      </div>
                      <div className="text-[10px] font-mono text-slate-400">
                        {(dev.sample_rate / 1000).toFixed(1).replace(/\.0$/, "")} kHz ·{" "}
                        {dev.channels} ch
                      </div>
                    </div>
                    {selected && <Check className="w-3.5 h-3.5 text-cyan-300 shrink-0" />}
                  </button>
                );
              })}
            </div>

            {/* Footer: Jump to 3.5s Live Mic Test */}
            <div
              className="px-2 py-1.5 border-t flex items-center justify-between"
              style={{ borderColor: "rgba(148,163,184,0.14)" }}
            >
              <button
                type="button"
                onClick={openMicSettings}
                className="w-full py-1.5 px-2.5 rounded-xl text-[10.5px] font-medium text-cyan-300 hover:bg-cyan-500/12 flex items-center justify-center gap-1.5 cursor-pointer transition-colors"
              >
                <Sliders className="w-3 h-3" />
                <span>3.5s Mic Test &amp; Voice Tuning</span>
              </button>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
};
