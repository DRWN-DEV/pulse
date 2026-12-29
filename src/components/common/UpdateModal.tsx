import React from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  ArrowRight,
  CheckCircle2,
  Download,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  X,
} from "lucide-react";
import { backdropVariants, modalVariants } from "../../lib/motion";
import { usePulse } from "../../store/PulseContext";
import { MarkdownRenderer } from "./MarkdownRenderer";

export const UpdateModal: React.FC = () => {
  const {
    appVersion,
    updateInfo,
    updateChecking,
    updateInstalling,
    updateProgress,
    updateModalOpen,
    setUpdateModalOpen,
    checkForUpdates,
    installAppUpdate,
  } = usePulse();

  const canClose = !updateInstalling;
  const targetVer = updateInfo?.version;
  const pct = Math.max(0, Math.min(100, Math.round(updateProgress?.percent ?? 0)));

  return (
    <AnimatePresence>
      {updateModalOpen && (
        <motion.div
          key="update-backdrop"
          variants={backdropVariants}
          initial="initial"
          animate="animate"
          exit="exit"
          className="fixed inset-0 z-50 flex items-center justify-center p-4"
          style={{ backgroundColor: "rgba(0,0,0,0.68)", backdropFilter: "blur(10px)" }}
          onClick={() => {
            if (canClose) setUpdateModalOpen(false);
          }}
        >
          <motion.div
            key="update-dialog"
            variants={modalVariants}
            initial="initial"
            animate="animate"
            exit="exit"
            className="w-full max-w-xl max-h-[82vh] rounded-2xl border flex flex-col overflow-hidden"
            style={{
              backgroundColor: "var(--bg-elevated)",
              borderColor: "var(--border-strong)",
              boxShadow: "var(--shadow-elevated)",
            }}
            onClick={(e) => e.stopPropagation()}
          >
            {/* Header */}
            <div
              className="px-5 py-4 border-b flex items-center justify-between gap-3 shrink-0"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <div className="flex items-center gap-2.5 min-w-0">
                <div
                  className="w-9 h-9 rounded-xl flex items-center justify-center shrink-0"
                  style={{
                    background: "linear-gradient(135deg, #10B981, #06B6D4)",
                    boxShadow: "0 0 18px rgba(16, 185, 129, 0.35)",
                  }}
                >
                  <Sparkles className="w-4 h-4 text-white" />
                </div>
                <div className="min-w-0">
                  <div className="flex items-center gap-2 flex-wrap">
                    <h2 className="text-sm font-semibold">
                      {updateInfo?.available && targetVer
                        ? `Pulse v${targetVer} Ready`
                        : "Pulse Software Updates"}
                    </h2>
                    <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono bg-emerald-500/15 text-emerald-300 border border-emerald-500/30">
                      <ShieldCheck className="w-3 h-3" />
                      Ed25519 Signed
                    </span>
                  </div>
                  <div className="flex items-center gap-1.5 text-[11px] font-mono mt-0.5" style={{ color: "var(--text-muted)" }}>
                    <span>v{appVersion}</span>
                    {updateInfo?.available && targetVer && (
                      <>
                        <ArrowRight className="w-3 h-3 text-emerald-400" />
                        <span className="text-emerald-400 font-semibold">v{targetVer}</span>
                      </>
                    )}
                    {updateInfo?.pub_date && (
                      <span className="opacity-70">· {updateInfo.pub_date.slice(0, 10)}</span>
                    )}
                  </div>
                </div>
              </div>

              {canClose && (
                <button
                  type="button"
                  onClick={() => setUpdateModalOpen(false)}
                  className="opacity-60 hover:opacity-100 cursor-pointer p-1"
                  aria-label="Close update modal"
                >
                  <X className="w-4 h-4" />
                </button>
              )}
            </div>

            {/* Body */}
            <div className="flex-1 overflow-y-auto p-5 space-y-4 text-xs">
              {updateInfo?.available ? (
                <>
                  <div
                    className="rounded-xl border p-3.5 space-y-2"
                    style={{
                      backgroundColor: "var(--bg-surface)",
                      borderColor: "var(--border-subtle)",
                    }}
                  >
                    <div
                      className="text-[10.5px] font-semibold uppercase tracking-wider"
                      style={{ color: "var(--text-muted)" }}
                    >
                      What&apos;s New in v{targetVer}
                    </div>
                    <div className="max-h-60 overflow-y-auto pr-1">
                      <MarkdownRenderer
                        content={
                          updateInfo.notes?.trim() ||
                          "Performance improvements, stability fixes, and signed security updates."
                        }
                        compact
                      />
                    </div>
                  </div>

                  <p className="text-[11px] leading-relaxed" style={{ color: "var(--text-muted)" }}>
                    Pulse verifies the cryptographic Ed25519 signature before installing. Your tasks,
                    storyboards, social logins, local AI models, and encrypted keys stay untouched.
                  </p>
                </>
              ) : (
                <div
                  className="rounded-xl border p-4 flex items-start gap-3"
                  style={{
                    backgroundColor: "var(--bg-surface)",
                    borderColor: "var(--border-subtle)",
                  }}
                >
                  <CheckCircle2 className="w-5 h-5 text-emerald-400 shrink-0 mt-0.5" />
                  <div className="space-y-1">
                    <div className="font-semibold text-[12.5px]">
                      {updateInfo?.status === "offline"
                        ? "Could Not Reach GitHub Releases"
                        : updateInfo?.status === "error"
                          ? "Update Check Error"
                          : `You're on Pulse v${appVersion}`}
                    </div>
                    <p className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                      {updateInfo?.message ||
                        "Pulse checks DRWN-DEV/pulse GitHub Releases automatically using Ed25519 signed manifests."}
                    </p>
                  </div>
                </div>
              )}

              {/* Live Progress Bar while Downloading / Installing */}
              {(updateInstalling || updateProgress?.phase === "error") && updateProgress && (
                <div
                  className="rounded-xl border p-3.5 space-y-2"
                  style={{
                    backgroundColor: "var(--bg-canvas)",
                    borderColor:
                      updateProgress.phase === "error"
                        ? "rgba(244, 63, 94, 0.45)"
                        : "var(--accent-border)",
                  }}
                >
                  <div className="flex items-center justify-between gap-2 text-[11px]">
                    <span className="font-medium truncate">{updateProgress.detail}</span>
                    <span className="font-mono font-semibold shrink-0" style={{ color: "var(--accent-hover)" }}>
                      {updateProgress.phase === "installing" || updateProgress.phase === "restarting"
                        ? "100%"
                        : `${pct}%`}
                    </span>
                  </div>
                  <div
                    className="h-2 rounded-full overflow-hidden"
                    style={{ backgroundColor: "var(--bg-surface)" }}
                  >
                    <motion.div
                      className="h-full rounded-full"
                      initial={false}
                      animate={{
                        width: `${
                          updateProgress.phase === "installing" ||
                          updateProgress.phase === "restarting"
                            ? 100
                            : pct
                        }%`,
                      }}
                      transition={{ duration: 0.2, ease: "easeOut" }}
                      style={{
                        background:
                          updateProgress.phase === "error"
                            ? "#F43F5E"
                            : "linear-gradient(90deg, #10B981, #06B6D4)",
                      }}
                    />
                  </div>
                </div>
              )}
            </div>

            {/* Footer */}
            <div
              className="px-5 py-3.5 border-t flex items-center justify-between gap-2 shrink-0"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <button
                type="button"
                disabled={updateChecking || updateInstalling}
                onClick={() => void checkForUpdates({ silent: false })}
                className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl border text-xs font-medium cursor-pointer disabled:opacity-50 hover:bg-white/5 transition-colors"
                style={{
                  backgroundColor: "var(--bg-surface)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-secondary)",
                }}
              >
                <RefreshCw className={`w-3.5 h-3.5 ${updateChecking ? "animate-spin" : ""}`} />
                {updateChecking ? "Checking..." : "Check Again"}
              </button>

              <div className="flex items-center gap-2">
                {canClose && (
                  <button
                    type="button"
                    onClick={() => setUpdateModalOpen(false)}
                    className="px-3 py-1.5 rounded-xl border text-xs font-medium cursor-pointer hover:bg-white/5 transition-colors"
                    style={{
                      backgroundColor: "var(--bg-surface)",
                      borderColor: "var(--border-subtle)",
                      color: "var(--text-secondary)",
                    }}
                  >
                    {updateInfo?.available ? "Later" : "Close"}
                  </button>
                )}

                {updateInfo?.available && (
                  <button
                    type="button"
                    disabled={updateInstalling}
                    onClick={() => void installAppUpdate()}
                    className="flex items-center gap-1.5 px-4 py-1.5 rounded-xl text-xs font-semibold text-white cursor-pointer disabled:opacity-60 hover:brightness-110 transition-all"
                    style={{
                      background: "linear-gradient(135deg, #10B981, #06B6D4)",
                      boxShadow: "0 0 18px rgba(16, 185, 129, 0.3)",
                    }}
                  >
                    <Download className="w-3.5 h-3.5" />
                    {updateInstalling
                      ? "Installing Update..."
                      : `Download & Install v${targetVer}`}
                  </button>
                )}
              </div>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
