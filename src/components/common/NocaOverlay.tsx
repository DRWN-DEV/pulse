import React, { useEffect, useRef, useState } from "react";
import { ShieldAlert, Zap } from "lucide-react";
import type { NocaBeaconDetail } from "../../lib/nocaBridge";
import { api } from "../../lib/tauri";

/**
 * Pulse-NOCA Holographic Action Beacon & Emergency Kill Switch Overlay.
 *
 * - Renders ZERO DOM nodes when idle (0% idle CPU/GPU cost).
 * - Displays a glowing cyan corner-reticle bracket around every UI element DARWIN acts upon (680 ms).
 * - Exposes a live bottom-center `NOCA Active · ESC Stop` kill switch pill while NOCA actions run
 *   and binds the `Escape` key to `api.nocaAbort()` immediately during active runs.
 */
export const NocaOverlay: React.FC = () => {
  const [beacon, setBeacon] = useState<NocaBeaconDetail | null>(null);
  const [busyLabel, setBusyLabel] = useState<string | null>(null);
  const [pillVisible, setPillVisible] = useState(false);
  const beaconTimerRef = useRef<number | null>(null);
  const pillTimerRef = useRef<number | null>(null);

  useEffect(() => {
    const onBeacon = (ev: Event) => {
      const detail = (ev as CustomEvent<NocaBeaconDetail>).detail;
      if (!detail || !detail.rect) return;
      setBeacon(detail);
      setPillVisible(true);
      if (beaconTimerRef.current) window.clearTimeout(beaconTimerRef.current);
      beaconTimerRef.current = window.setTimeout(() => setBeacon(null), 680);
      if (pillTimerRef.current) window.clearTimeout(pillTimerRef.current);
      pillTimerRef.current = window.setTimeout(() => setPillVisible(false), 2400);
    };

    const onBusy = (ev: Event) => {
      const detail = (ev as CustomEvent<{ active: boolean; label: string }>).detail;
      if (!detail) return;
      if (detail.active) {
        setBusyLabel(detail.label || "Executing UI Action");
        setPillVisible(true);
        if (pillTimerRef.current) window.clearTimeout(pillTimerRef.current);
      } else {
        setBusyLabel(null);
        if (pillTimerRef.current) window.clearTimeout(pillTimerRef.current);
        pillTimerRef.current = window.setTimeout(() => setPillVisible(false), 2000);
      }
    };

    window.addEventListener("pulse:noca-beacon", onBeacon);
    window.addEventListener("pulse:noca-busy", onBusy);
    let unlistenScreen: (() => void) | null = null;
    void api
      .onEvent<{ active: boolean; action: string; label?: string }>(
        "pulse://noca-screen-action",
        (ev) => {
          if (ev.active) {
            setBusyLabel(`${ev.action}${ev.label ? ` · ${ev.label}` : ""}`);
            setPillVisible(true);
            if (pillTimerRef.current) window.clearTimeout(pillTimerRef.current);
          } else {
            setBusyLabel(null);
            if (pillTimerRef.current) window.clearTimeout(pillTimerRef.current);
            pillTimerRef.current = window.setTimeout(() => setPillVisible(false), 1800);
          }
        }
      )
      .then((fn) => {
        unlistenScreen = fn;
      });
    return () => {
      window.removeEventListener("pulse:noca-beacon", onBeacon);
      window.removeEventListener("pulse:noca-busy", onBusy);
      unlistenScreen?.();
      if (beaconTimerRef.current) window.clearTimeout(beaconTimerRef.current);
      if (pillTimerRef.current) window.clearTimeout(pillTimerRef.current);
    };
  }, []);

  useEffect(() => {
    if (!busyLabel && !pillVisible) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && busyLabel) {
        void api.nocaAbort();
        setBusyLabel(null);
        setBeacon(null);
        setPillVisible(false);
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [busyLabel, pillVisible]);

  if (!beacon && !pillVisible) return null;

  return (
    <div
      data-noca-ignore="true"
      className="fixed inset-0 pointer-events-none z-[9998]"
      aria-hidden="true"
    >
      {/* Holographic Cyan Reticle around acted target */}
      {beacon?.rect && (
        <div
          className="fixed rounded-lg transition-all duration-150"
          style={{
            left: Math.max(2, beacon.rect.x - 4),
            top: Math.max(2, beacon.rect.y - 4),
            width: beacon.rect.w + 8,
            height: beacon.rect.h + 8,
            border: "1.5px solid rgba(34, 211, 238, 0.95)",
            boxShadow:
              "0 0 0 3px rgba(34, 211, 238, 0.22), 0 0 24px rgba(34, 211, 238, 0.45)",
            background: "rgba(34, 211, 238, 0.06)",
          }}
        >
          <div
            className="absolute -top-6 left-0 flex items-center gap-1 px-2 py-0.5 rounded-md font-mono text-[10px] font-semibold tracking-wide whitespace-nowrap"
            style={{
              backgroundColor: "rgba(6, 14, 26, 0.94)",
              border: "1px solid rgba(34, 211, 238, 0.65)",
              color: "#67E8F9",
              boxShadow: "0 4px 16px rgba(0, 0, 0, 0.55)",
            }}
          >
            <Zap className="w-2.5 h-2.5 text-cyan-300" />
            <span>NOCA · {beacon.action}</span>
            {beacon.label && (
              <span className="opacity-80 max-w-[180px] truncate">“{beacon.label}”</span>
            )}
          </div>
        </div>
      )}

      {/* Live NOCA Status & Emergency Kill-Switch Pill */}
      {pillVisible && (
        <div className="fixed bottom-12 left-1/2 -translate-x-1/2 pointer-events-auto">
          <div
            className="flex items-center gap-2.5 px-3 py-1.5 rounded-full text-[11px] font-medium shadow-2xl"
            style={{
              backgroundColor: "rgba(7, 15, 28, 0.92)",
              border: "1px solid rgba(34, 211, 238, 0.45)",
              backdropFilter: "blur(12px)",
              boxShadow: "0 8px 30px rgba(0, 0, 0, 0.55), 0 0 18px rgba(34, 211, 238, 0.18)",
              color: "#E0F2FE",
            }}
          >
            <span className="relative flex h-2 w-2">
              <span className="animate-ping absolute inline-flex h-full w-full rounded-full bg-cyan-400 opacity-75" />
              <span className="relative inline-flex rounded-full h-2 w-2 bg-cyan-300" />
            </span>
            <span className="font-mono text-[10px] tracking-wider uppercase text-cyan-300">
              Pulse-NOCA
            </span>
            <span className="text-[11px] text-slate-200 max-w-[220px] truncate">
              {busyLabel ?? "Action Verified"}
            </span>
            <button
              type="button"
              onClick={() => {
                void api.nocaAbort();
                setBusyLabel(null);
                setBeacon(null);
                setPillVisible(false);
              }}
              className="flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-semibold transition-colors hover:bg-rose-500/30"
              style={{
                backgroundColor: "rgba(244, 63, 94, 0.18)",
                border: "1px solid rgba(244, 63, 94, 0.45)",
                color: "#FDA4AF",
              }}
            >
              <ShieldAlert className="w-3 h-3" />
              ESC Stop
            </button>
          </div>
        </div>
      )}
    </div>
  );
};
