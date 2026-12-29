import React, { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  ArrowLeft,
  ArrowRight,
  Camera,
  Columns2,
  Copy,
  Eraser,
  ExternalLink,
  Eye,
  EyeOff,
  FilePenLine,
  FileText,
  ListTodo,
  Monitor,
  MoonStar,
  Pencil,
  Plus,
  RefreshCw,
  Shield,
  ShieldCheck,
  Smartphone,
  Trash2,
  Users,
  Volume2,
  VolumeX,
  Zap,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import { NotesView } from "../productivity/NotesView";
import { TaskRow } from "../productivity/TaskRow";
import { ContentDraftsView } from "../studio/ContentDraftsView";

export const SocialViewport: React.FC = () => {
  const {
    section,
    activeSocialId,
    selectSocialAccount,
    socialAccounts,
    openAddSocialModal,
    openEditSocialModal,
    focusShield,
    toggleFocusShield,
    splitViewMode,
    setSplitViewMode,
    sleepSocial,
    deleteSocialAccount,
    refreshSocial,
    refreshStudio,
    activeBoardId,
    pushToast,
    tasks,
    quickCapture,
    sidebarCollapsed,
  } = usePulse();

  const account = socialAccounts.find((a) => a.id === activeSocialId) ?? socialAccounts[0] ?? null;
  const platformSiblings = account
    ? socialAccounts.filter(
        (a) => a.platform.toLowerCase() === account.platform.toLowerCase()
      )
    : [];
  const dockRef = useRef<HTMLDivElement>(null);
  const activatedIdRef = useRef<string | null>(null);
  const activatingRef = useRef(false);
  const lastSyncedBoundsRef = useRef<string | null>(null);
  const resizeRafRef = useRef<number | null>(null);
  const sectionRef = useRef(section);
  sectionRef.current = section;
  const mountedRef = useRef(true);
  const [urlBar, setUrlBar] = useState("");
  const [manuallySleptId, setManuallySleptId] = useState<string | null>(null);
  const [splitQuickText, setSplitQuickText] = useState("");
  const [confirmClear, setConfirmClear] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [snipping, setSnipping] = useState(false);
  const [dockStatus, setDockStatus] = useState<"docking" | "ready" | "error">("docking");
  const [dockError, setDockError] = useState<string | null>(null);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      if (sectionRef.current !== "social") {
        void api.hideAllSocial(true);
      }
    };
  }, []);

  useEffect(() => {
    if (account) {
      setUrlBar(account.current_url || account.url);
      setConfirmClear(false);
      setConfirmDelete(false);
    }
  }, [account?.id, account?.current_url, account?.url]);

  const measureAndSync = useCallback(
    async (activate: boolean) => {
      // Never dock or show native WebView2 if we already left Social Spaces or are exiting AnimatePresence
      if (!mountedRef.current || sectionRef.current !== "social") return;
      if (!account || !dockRef.current) return;
      if (focusShield || manuallySleptId === account.id) return;
      const rect = dockRef.current.getBoundingClientRect();
      if (rect.width < 80 || rect.height < 80) return;
      const bounds = {
        x: Math.round(rect.left),
        y: Math.round(rect.top),
        width: Math.round(rect.width),
        height: Math.round(rect.height),
      };
      try {
        if (activate) {
          if (activatingRef.current) return;
          activatingRef.current = true;
          lastSyncedBoundsRef.current = null;
          setDockStatus("docking");
          setDockError(null);
          await api.activateSocial(account.id, bounds);
          if (!mountedRef.current || sectionRef.current !== "social") {
            void api.hideAllSocial(true);
            return;
          }
          activatedIdRef.current = account.id;
          lastSyncedBoundsRef.current = `${bounds.x},${bounds.y},${bounds.width},${bounds.height}`;
          setDockStatus("ready");
          await refreshSocial();
        } else {
          if (activatedIdRef.current !== account.id) {
            // Bounds just became valid after mount/layout -> activate now!
            void measureAndSync(true);
            return;
          }
          const boundsKey = `${bounds.x},${bounds.y},${bounds.width},${bounds.height}`;
          if (lastSyncedBoundsRef.current === boundsKey) return;
          lastSyncedBoundsRef.current = boundsKey;
          await api.syncSocialBounds(bounds);
        }
      } catch (e) {
        console.error("Social WebView sync failed", e);
        if (activate && mountedRef.current && sectionRef.current === "social") {
          setDockStatus("error");
          setDockError(String(e));
        }
      } finally {
        if (activate) {
          activatingRef.current = false;
        }
      }
    },
    [account, focusShield, manuallySleptId, refreshSocial]
  );

  useEffect(() => {
    if (section !== "social") {
      activatedIdRef.current = null;
      lastSyncedBoundsRef.current = null;
      void api.hideAllSocial(true);
      return;
    }
    if (!account) return;
    activatedIdRef.current = null;
    lastSyncedBoundsRef.current = null;
    if (focusShield || manuallySleptId === account.id) {
      void api.hideAllSocial(false);
      return;
    }
    setDockStatus("docking");
    setDockError(null);
    const t = window.setTimeout(() => void measureAndSync(true), 60);
    const watchdog = window.setTimeout(() => {
      if (mountedRef.current && sectionRef.current === "social" && activatedIdRef.current !== account.id) {
        setDockStatus((cur) => (cur === "docking" ? "error" : cur));
        setDockError((cur) => cur ?? "Native WebView2 took too long to dock. Click Retry Dock.");
      }
    }, 8000);
    return () => {
      window.clearTimeout(t);
      window.clearTimeout(watchdog);
    };
  }, [section, account?.id, focusShield, manuallySleptId, measureAndSync]);

  useEffect(() => {
    if (section !== "social") return;
    const el = dockRef.current;
    if (!el) return;
    const scheduleBoundsSync = () => {
      if (!mountedRef.current || sectionRef.current !== "social") return;
      if (resizeRafRef.current !== null) return;
      resizeRafRef.current = window.requestAnimationFrame(() => {
        resizeRafRef.current = null;
        if (mountedRef.current && sectionRef.current === "social") {
          void measureAndSync(false);
        }
      });
    };
    const ro = new ResizeObserver(scheduleBoundsSync);
    ro.observe(el);
    window.addEventListener("resize", scheduleBoundsSync);
    const transTimer = window.setTimeout(scheduleBoundsSync, 260);
    const settleTimer = window.setTimeout(scheduleBoundsSync, 360);
    return () => {
      ro.disconnect();
      window.removeEventListener("resize", scheduleBoundsSync);
      if (resizeRafRef.current !== null) {
        window.cancelAnimationFrame(resizeRafRef.current);
        resizeRafRef.current = null;
      }
      window.clearTimeout(transTimer);
      window.clearTimeout(settleTimer);
    };
  }, [section, measureAndSync, splitViewMode, sidebarCollapsed]);

  if (!account) {
    return (
      <div className="h-full flex items-center justify-center text-xs" style={{ color: "var(--text-muted)" }}>
        Select a Social Space from the left rail.
      </div>
    );
  }

  const isSlept = manuallySleptId === account.id;
  const activeTasks = tasks
    .filter((t) => t.status !== "done" && t.status !== "archived")
    .slice(0, 18);

  const handleNavSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!urlBar.trim()) return;
    try {
      await api.socialNavAction(account.id, "goto", urlBar.trim());
    } catch (err) {
      pushToast(String(err), "error");
    }
  };

  const handleInstantSnip = async () => {
    if (snipping) return;
    setSnipping(true);
    try {
      const card = await api.captureSocialFrame(account.id, activeBoardId, null);
      await refreshStudio(activeBoardId);
      pushToast(`Snipped "${card.title}" straight into active Storyboard!`, "success");
    } catch (err) {
      pushToast(`Snip failed: ${String(err)}`, "error");
    } finally {
      setSnipping(false);
    }
  };

  return (
    <div className="h-full flex flex-col overflow-hidden">
      {/* Multi-Account Isolated Profile Switcher Strip */}
      <div
        className="h-9 shrink-0 px-2.5 border-b flex items-center gap-2 min-w-0 overflow-hidden"
        style={{
          backgroundColor: "var(--bg-rail)",
          borderColor: "var(--border-subtle)",
        }}
      >
        <span
          className="text-[10px] font-mono uppercase tracking-wider flex items-center gap-1 shrink-0"
          style={{ color: "var(--text-muted)" }}
        >
          <Users className="w-3 h-3" />
          {platformSiblings.length > 1
            ? `${platformSiblings.length} Accounts`
            : "Account"}
        </span>

        <div className="flex-1 flex items-center gap-1 min-w-0 overflow-x-auto no-scrollbar">
          {platformSiblings.map((sib, idx) => {
            const isCurrent = sib.id === account.id;
            const dotColor =
              sib.runtime_state === "active"
                ? "#10B981"
                : sib.runtime_state === "background"
                  ? "#F59E0B"
                  : "rgba(148,163,184,0.4)";
            const badgeText =
              sib.account_label || (platformSiblings.length > 1 ? (idx === 0 ? "Main" : `#${idx + 1}`) : "");
            return (
              <button
                key={sib.id}
                type="button"
                onClick={() => {
                  setManuallySleptId(null);
                  selectSocialAccount(sib.id);
                }}
                className="relative flex items-center gap-1.5 px-2.5 py-1 rounded-lg text-[11px] font-medium cursor-pointer transition-colors shrink-0"
                style={{
                  color: isCurrent ? "var(--text-primary)" : "var(--text-secondary)",
                  backgroundColor: isCurrent ? "var(--bg-surface)" : "transparent",
                  border: `1px solid ${
                    isCurrent
                      ? sib.color === "#E4E4E7"
                        ? "var(--accent-border)"
                        : `${sib.color}66`
                      : "transparent"
                  }`,
                }}
                title={`${sib.name}${badgeText ? ` · ${badgeText}` : ""} (${sib.runtime_state} · isolated profile: ${sib.profile_dir_key})`}
              >
                <span
                  className="w-2 h-2 rounded-full shrink-0"
                  style={{ backgroundColor: sib.color }}
                />
                <span className="truncate max-w-[140px]">{sib.name}</span>
                {badgeText && (
                  <span
                    className="text-[9.5px] font-mono px-1 rounded"
                    style={{
                      backgroundColor: "var(--bg-canvas)",
                      color: "var(--text-muted)",
                    }}
                  >
                    {badgeText}
                  </span>
                )}
                <span
                  className="w-1.5 h-1.5 rounded-full shrink-0"
                  style={{ backgroundColor: dotColor }}
                />
              </button>
            );
          })}

          <button
            type="button"
            onClick={() =>
              openAddSocialModal({
                platform: account.platform,
                name: account.name,
                url: account.url,
                icon: account.icon,
                color: account.color,
              })
            }
            className="flex items-center gap-1 px-2 py-1 rounded-lg border border-dashed text-[10.5px] font-medium cursor-pointer hover:bg-white/10 transition-colors shrink-0"
            style={{
              borderColor: "var(--border-strong)",
              color: "var(--accent-hover)",
            }}
            title={`Add another isolated ${account.platform} account (separate cookies & login)`}
          >
            <Plus className="w-3 h-3" />
            Add Account
          </button>
        </div>

        <div className="flex items-center gap-1.5 shrink-0 pl-1">
          <span
            className="hidden xl:inline-flex items-center gap-1 text-[10px] font-mono px-2 py-0.5 rounded-md max-w-[155px] truncate"
            style={{
              backgroundColor: "var(--bg-canvas)",
              color: "var(--text-muted)",
            }}
            title={`Cookies, cache & localStorage are isolated inside social_profiles/${account.profile_dir_key}${account.auto_sleep_mins === 0 ? " · Keep Alive ON" : ""}`}
          >
            <ShieldCheck className="w-3 h-3 text-emerald-400 shrink-0" />
            <span className="truncate">{account.profile_dir_key}</span>
          </span>
          <button
            type="button"
            onClick={() => openEditSocialModal(account)}
            className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[10.5px] cursor-pointer hover:bg-white/10 transition-colors shrink-0"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
            title="Edit account name, @handle, badge color, or Keep Alive / sleep timeout"
          >
            <Pencil className="w-3 h-3" />
            <span className="hidden md:inline">Edit</span>
          </button>
        </div>
      </div>

      {/* Native Social Quick Navigation + Creator Controls Bar */}
      <div
        className="h-11 shrink-0 px-2.5 border-b flex items-center gap-1.5 min-w-0 overflow-x-auto"
        style={{
          backgroundColor: "var(--bg-surface)",
          borderColor: "var(--border-subtle)",
        }}
      >
        {/* Back / Forward / Reload */}
        <div className="flex items-center gap-0.5 shrink-0">
          <button
            onClick={() => void api.socialNavAction(account.id, "back")}
            className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
            style={{ color: "var(--text-secondary)" }}
            title="Back"
          >
            <ArrowLeft className="w-3.5 h-3.5" />
          </button>
          <button
            onClick={() => void api.socialNavAction(account.id, "forward")}
            className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
            style={{ color: "var(--text-secondary)" }}
            title="Forward"
          >
            <ArrowRight className="w-3.5 h-3.5" />
          </button>
          <button
            onClick={() => void api.socialNavAction(account.id, "reload")}
            className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
            style={{ color: "var(--text-secondary)" }}
            title="Reload"
          >
            <RefreshCw className="w-3.5 h-3.5" />
          </button>
        </div>

        {/* Profile Pill + Editable URL Bar */}
        <form onSubmit={handleNavSubmit} className="flex-1 flex items-center gap-1.5 min-w-[110px]">
          <span
            className="px-2 py-0.5 rounded-md text-[10.5px] font-semibold shrink-0 hidden 2xl:inline-flex items-center gap-1.5"
            style={{
              backgroundColor: `${account.color}24`,
              color: account.color === "#E4E4E7" ? "var(--text-primary)" : account.color,
            }}
            title={`Isolated persistent profile: ${account.profile_dir_key}`}
          >
            <span className="w-1.5 h-1.5 rounded-full" style={{ backgroundColor: account.color }} />
            {account.name}
          </span>
          <input
            value={urlBar}
            onChange={(e) => setUrlBar(e.target.value)}
            className="flex-1 min-w-0 h-7 px-2 rounded-lg border text-[11px] font-mono outline-none"
            style={{
              backgroundColor: "var(--bg-canvas)",
              borderColor: "var(--border-subtle)",
              color: "var(--text-secondary)",
            }}
          />
        </form>

        {/* Creator Superpowers: Telegram Web A/K Switcher OR Distraction Feed Blocker, Instant Reference Snip, Zoom, UA Switcher */}
        <div className="flex items-center gap-1 shrink-0">
          {account.platform.toLowerCase() === "telegram" ? (
            <div
              className="flex items-center rounded-lg border p-0.5 h-7"
              style={{ borderColor: "rgba(38, 165, 228, 0.35)", backgroundColor: "var(--bg-canvas)" }}
              title="Full Desktop Browser Mode active (Drag-Drop, Mic/Cam, Clipboard, Fullscreen). Switch between Telegram Web A and Web K."
            >
              {(
                [
                  { id: "a", label: "Web A", url: "https://web.telegram.org/a/" },
                  { id: "k", label: "Web K", url: "https://web.telegram.org/k/" },
                ] as const
              ).map((ver) => {
                const isVer = urlBar.toLowerCase().includes(`/web.telegram.org/${ver.id}`) || urlBar.toLowerCase().includes(`telegram.org/${ver.id}`);
                return (
                  <button
                    key={ver.id}
                    type="button"
                    onClick={async () => {
                      setUrlBar(ver.url);
                      await api.socialNavAction(account.id, "goto", ver.url);
                      pushToast(`Switched Telegram to ${ver.label} (Full Desktop Browser)`, "info");
                    }}
                    className="px-2 py-0.5 rounded-md text-[10px] font-semibold cursor-pointer transition-colors"
                    style={{
                      backgroundColor: isVer ? "rgba(38, 165, 228, 0.22)" : "transparent",
                      color: isVer ? "#38BDF8" : "var(--text-muted)",
                    }}
                  >
                    {ver.label}
                  </button>
                );
              })}
            </div>
          ) : (
            /* Distraction-Free Feed Blocker */
            <button
              onClick={async () => {
                await api.setSocialFeedBlocker(account.id, !account.feed_blocker);
                await refreshSocial();
                pushToast(
                  !account.feed_blocker
                    ? `Feed Blocker ON for ${account.name} — algorithmic feeds hidden!`
                    : `Feed Blocker OFF for ${account.name}`,
                  !account.feed_blocker ? "success" : "info"
                );
              }}
              className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[10.5px] font-medium cursor-pointer transition-all"
              style={{
                backgroundColor: account.feed_blocker ? "rgba(16,185,129,0.18)" : "transparent",
                borderColor: account.feed_blocker ? "rgba(16,185,129,0.45)" : "var(--border-subtle)",
                color: account.feed_blocker ? "#34D399" : "var(--text-secondary)",
              }}
              title="Distraction-Free Feed Blocker (hides Home feed / Reels / Shorts / Trending via CSS injection)"
            >
              {account.feed_blocker ? <EyeOff className="w-3 h-3" /> : <Eye className="w-3 h-3" />}
              <span className="hidden lg:inline">No-Feed</span>
            </button>
          )}

          {/* Instant Reference Capture -> Storyboard */}
          <button
            disabled={snipping || isSlept || focusShield}
            onClick={() => void handleInstantSnip()}
            className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[10.5px] font-medium cursor-pointer hover:bg-cyan-500/15 text-cyan-400 disabled:opacity-40"
            style={{ borderColor: "rgba(34,211,238,0.35)" }}
            title="Instant Reference Capture — snip live frame directly into active Storyboard!"
          >
            <Camera className="w-3 h-3" />
            <span className="hidden xl:inline">{snipping ? "Snipping..." : "Snip → Board"}</span>
          </button>

          {/* Per-Tab Zoom */}
          <div className="hidden xl:flex items-center rounded-lg border px-1 h-7" style={{ borderColor: "var(--border-subtle)" }}>
            <button
              onClick={async () => {
                await api.setSocialZoom(account.id, Math.max(0.5, +(account.zoom_level - 0.1).toFixed(2)));
                await refreshSocial();
              }}
              className="p-0.5 hover:bg-white/10 rounded cursor-pointer"
              title="Zoom out"
            >
              <ZoomOut className="w-3 h-3" />
            </button>
            <span className="font-mono text-[9.5px] px-1 opacity-75">
              {Math.round((account.zoom_level || 1) * 100)}%
            </span>
            <button
              onClick={async () => {
                await api.setSocialZoom(account.id, Math.min(2.0, +(account.zoom_level + 0.1).toFixed(2)));
                await refreshSocial();
              }}
              className="p-0.5 hover:bg-white/10 rounded cursor-pointer"
              title="Zoom in"
            >
              <ZoomIn className="w-3 h-3" />
            </button>
          </div>

          {/* Desktop vs Mobile User-Agent Switcher */}
          <button
            onClick={async () => {
              const nextMode = account.user_agent_mode === "mobile" ? "desktop" : "mobile";
              await api.setSocialUaMode(account.id, nextMode);
              await refreshSocial();
              pushToast(`Switched ${account.name} to ${nextMode.toUpperCase()} User-Agent`, "info");
            }}
            className="p-1.5 rounded-lg border hover:bg-white/10 cursor-pointer"
            style={{
              borderColor:
                account.user_agent_mode === "mobile" ? "var(--accent-border)" : "var(--border-subtle)",
              color:
                account.user_agent_mode === "mobile" ? "var(--accent-hover)" : "var(--text-secondary)",
            }}
            title={`User-Agent: ${account.user_agent_mode} (click to switch Desktop / Mobile view)`}
          >
            {account.user_agent_mode === "mobile" ? (
              <Smartphone className="w-3.5 h-3.5" />
            ) : (
              <Monitor className="w-3.5 h-3.5" />
            )}
          </button>

          <button
            onClick={async () => {
              await api.setSocialMuted(account.id, !account.muted);
              await refreshSocial();
            }}
            className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
            style={{ color: account.muted ? "#FB7185" : "var(--text-secondary)" }}
            title={account.muted ? "Unmute WebView audio" : "Mute WebView audio"}
          >
            {account.muted ? <VolumeX className="w-3.5 h-3.5" /> : <Volume2 className="w-3.5 h-3.5" />}
          </button>

          <button
            onClick={async () => {
              if (isSlept) {
                setManuallySleptId(null);
              } else {
                setManuallySleptId(account.id);
                await sleepSocial(account.id);
              }
            }}
            className="p-1.5 rounded-lg border hover:bg-white/10 cursor-pointer"
            style={{
              borderColor: "var(--border-subtle)",
              color: isSlept ? "#34D399" : "var(--text-secondary)",
            }}
            title={isSlept ? "Wake WebView" : "Hibernate WebView (Free RAM)"}
          >
            {isSlept ? <Zap className="w-3.5 h-3.5" /> : <MoonStar className="w-3.5 h-3.5" />}
          </button>

          {/* Split-View Mode Switcher: Tasks | Captions Vault | Notes */}
          <div
            className="flex items-center rounded-lg border p-0.5"
            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
          >
            {(
              [
                { id: "tasks", label: "Tasks", icon: <ListTodo className="w-3 h-3" /> },
                { id: "drafts", label: "Captions", icon: <FilePenLine className="w-3 h-3" /> },
                { id: "notes", label: "Notes", icon: <FileText className="w-3 h-3" /> },
              ] as const
            ).map((m) => {
              const active = splitViewMode === m.id;
              return (
                <button
                  key={m.id}
                  onClick={() => setSplitViewMode(active ? "none" : m.id)}
                  className="relative flex items-center gap-1 px-1.5 py-1 rounded-md text-[10.5px] font-medium cursor-pointer transition-colors"
                  style={{
                    color: active ? "var(--accent-hover)" : "var(--text-muted)",
                  }}
                  title={`Split-View: ${m.label}`}
                >
                  {active && (
                    <motion.span
                      layoutId="split-mode-pill"
                      transition={springs.pill}
                      className="absolute inset-0 rounded-md"
                      style={{ backgroundColor: "var(--accent-soft)" }}
                    />
                  )}
                  <span className="relative z-10 flex items-center gap-1">
                    {m.icon}
                    <span className="hidden 2xl:inline">{m.label}</span>
                  </span>
                </button>
              );
            })}
          </div>

          <button
            onClick={() => {
              void api.copyTextToClipboard(urlBar);
              pushToast("Copied URL", "success");
            }}
            className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
            style={{ color: "var(--text-muted)" }}
            title="Copy URL"
          >
            <Copy className="w-3.5 h-3.5" />
          </button>

          <button
            onClick={() => void api.openExternal(urlBar || account.url)}
            className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
            style={{ color: "var(--text-muted)" }}
            title="Open External"
          >
            <ExternalLink className="w-3.5 h-3.5" />
          </button>

          {confirmClear ? (
            <button
              onClick={async () => {
                setConfirmClear(false);
                setManuallySleptId(account.id);
                await api.clearSocialSession(account.id);
                await refreshSocial();
                pushToast(`Cleared cookies & cache for ${account.name}`, "warning");
                setManuallySleptId(null);
              }}
              className="px-2 py-1 rounded-lg bg-rose-500 text-white text-[10px] font-semibold cursor-pointer"
            >
              Confirm?
            </button>
          ) : (
            <button
              onClick={() => setConfirmClear(true)}
              className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
              style={{ color: "var(--text-muted)" }}
              title="Clear Session & Cookies"
            >
              <Eraser className="w-3.5 h-3.5" />
            </button>
          )}

          {confirmDelete ? (
            <button
              onClick={() => {
                setConfirmDelete(false);
                void deleteSocialAccount(account.id);
              }}
              className="px-2 py-1 rounded-lg bg-rose-600 text-white text-[10px] font-semibold cursor-pointer"
              title="Click again to permanently remove this account and delete its isolated profile"
            >
              Remove?
            </button>
          ) : (
            <button
              onClick={() => setConfirmDelete(true)}
              className="p-1.5 rounded-lg hover:bg-rose-500/15 hover:text-rose-400 cursor-pointer"
              style={{ color: "var(--text-muted)" }}
              title="Remove account"
            >
              <Trash2 className="w-3.5 h-3.5" />
            </button>
          )}
        </div>
      </div>

      {/* Main Dock + Split-View Companion */}
      <div className="flex-1 flex min-h-0 overflow-hidden">
        <AnimatePresence initial={false}>
          {splitViewMode !== "none" && (
            <motion.div
              key="split-companion"
              initial={{ width: 0, opacity: 0 }}
              animate={{ width: 430, opacity: 1 }}
              exit={{ width: 0, opacity: 0 }}
              transition={springs.panel}
              className="shrink-0 border-r overflow-hidden"
              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
            >
              <div className="w-[430px] h-full flex flex-col overflow-hidden">
                <div
                  className="px-3.5 py-2 border-b flex items-center justify-between text-xs font-semibold"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  <span className="flex items-center gap-1.5">
                    <Columns2 className="w-3.5 h-3.5" style={{ color: "var(--accent)" }} />
                    {splitViewMode === "tasks"
                      ? "Split-View Tasks"
                      : splitViewMode === "drafts"
                        ? "Content Drafts & Caption Vault"
                        : "Split-View Scratchpad"}
                  </span>
                  <button
                    onClick={() => setSplitViewMode("none")}
                    className="text-[11px] opacity-60 hover:opacity-100 cursor-pointer"
                  >
                    Close
                  </button>
                </div>

                {splitViewMode === "tasks" ? (
                  <div className="flex-1 flex flex-col min-h-0 p-3 space-y-2.5">
                    <form
                      onSubmit={async (e) => {
                        e.preventDefault();
                        if (!splitQuickText.trim()) return;
                        await quickCapture(splitQuickText.trim());
                        setSplitQuickText("");
                      }}
                      className="flex items-center gap-1.5"
                    >
                      <input
                        value={splitQuickText}
                        onChange={(e) => setSplitQuickText(e.target.value)}
                        placeholder="Quick capture task..."
                        className="flex-1 px-2.5 py-1.5 rounded-lg border text-xs outline-none"
                        style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                      />
                      <button
                        type="submit"
                        className="p-1.5 rounded-lg text-white cursor-pointer"
                        style={{ backgroundColor: "var(--accent)" }}
                      >
                        <Plus className="w-3.5 h-3.5" />
                      </button>
                    </form>
                    <div className="flex-1 overflow-y-auto space-y-1.5">
                      <AnimatePresence mode="popLayout" initial={false}>
                        {activeTasks.map((t) => (
                          <TaskRow key={t.id} task={t} compact />
                        ))}
                      </AnimatePresence>
                    </div>
                  </div>
                ) : splitViewMode === "drafts" ? (
                  <div className="flex-1 min-h-0">
                    <ContentDraftsView
                      compact
                      filterPlatform={account.platform}
                      filterAccountId={account.id}
                      accountName={
                        account.account_label
                          ? `${account.name} (${account.account_label})`
                          : account.name
                      }
                    />
                  </div>
                ) : (
                  <div className="flex-1 min-h-0">
                    <NotesView compact />
                  </div>
                )}
              </div>
            </motion.div>
          )}
        </AnimatePresence>

        {/* Native WebView2 Dock Container */}
        <div ref={dockRef} className="flex-1 relative min-w-0 min-h-0" style={{ backgroundColor: "var(--bg-canvas)" }}>
          {focusShield ? (
            <motion.div
              initial={{ opacity: 0, scale: 0.97 }}
              animate={{ opacity: 1, scale: 1 }}
              transition={springs.modal}
              className="absolute inset-0 flex flex-col items-center justify-center p-8 text-center space-y-4"
            >
              <div
                className="w-16 h-16 rounded-2xl flex items-center justify-center border"
                style={{
                  backgroundColor: "rgba(244, 63, 94, 0.14)",
                  borderColor: "rgba(244, 63, 94, 0.35)",
                }}
              >
                <Shield className="w-8 h-8 text-rose-400" />
              </div>
              <div className="space-y-1 max-w-sm">
                <h2 className="text-base font-semibold">Focus Shield Engaged</h2>
                <p className="text-xs leading-relaxed" style={{ color: "var(--text-muted)" }}>
                  <strong>{account.name}</strong> and all other social webviews are locked and muted at the native WebView2 layer.
                </p>
              </div>
              <button
                onClick={() => void toggleFocusShield(false)}
                className="px-4 py-2 rounded-xl border text-xs font-medium cursor-pointer hover:bg-white/5"
                style={{ borderColor: "var(--border-strong)" }}
              >
                Disengage Focus Shield
              </button>
            </motion.div>
          ) : isSlept ? (
            <motion.div
              initial={{ opacity: 0, scale: 0.97 }}
              animate={{ opacity: 1, scale: 1 }}
              transition={springs.modal}
              className="absolute inset-0 flex flex-col items-center justify-center p-8 text-center space-y-4"
            >
              <div
                className="w-16 h-16 rounded-2xl flex items-center justify-center border"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              >
                <MoonStar className="w-8 h-8 text-emerald-400" />
              </div>
              <div className="space-y-1 max-w-sm">
                <h2 className="text-base font-semibold">{account.name} is Hibernating</h2>
                <p className="text-xs leading-relaxed" style={{ color: "var(--text-muted)" }}>
                  Renderer unloaded (0 MB active RAM). Login cookies remain isolated in{" "}
                  <code className="font-mono text-[10.5px]">{account.profile_dir_key}</code>.
                </p>
              </div>
              <button
                onClick={() => setManuallySleptId(null)}
                className="flex items-center gap-1.5 px-4 py-2 rounded-xl text-xs font-semibold text-white cursor-pointer"
                style={{ backgroundColor: "var(--accent)" }}
              >
                <Zap className="w-3.5 h-3.5" />
                Wake {account.name}
              </button>
            </motion.div>
          ) : dockStatus === "error" ? (
            <div className="absolute inset-0 flex flex-col items-center justify-center p-8 text-center space-y-3">
              <div className="text-sm font-semibold text-rose-400">
                Couldn&apos;t dock {account.name}
              </div>
              <p className="text-xs max-w-md opacity-75">{dockError}</p>
              <div className="flex items-center gap-2">
                <button
                  onClick={() => {
                    activatedIdRef.current = null;
                    void measureAndSync(true);
                  }}
                  className="px-3.5 py-1.5 rounded-xl text-xs font-semibold text-white cursor-pointer"
                  style={{ backgroundColor: "var(--accent)" }}
                >
                  Retry Dock
                </button>
                <button
                  onClick={() => void api.openExternal(urlBar || account.url)}
                  className="px-3.5 py-1.5 rounded-xl border text-xs cursor-pointer hover:bg-white/5"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  Open External
                </button>
              </div>
            </div>
          ) : dockStatus === "ready" ? (
            <div className="absolute inset-0 flex flex-col items-center justify-center text-xs gap-2 opacity-60" style={{ color: "var(--text-muted)" }}>
              <span>{account.name} docked natively ({account.profile_dir_key})</span>
              <button
                onClick={() => {
                  activatedIdRef.current = null;
                  void measureAndSync(true);
                }}
                className="px-3 py-1 rounded-lg border text-[11px] cursor-pointer hover:bg-white/5"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                Re-sync Viewport
              </button>
            </div>
          ) : (
            <div className="absolute inset-0 flex flex-col items-center justify-center text-xs gap-2" style={{ color: "var(--text-muted)" }}>
              <div
                className="w-5 h-5 rounded-full border-2 border-t-transparent animate-spin"
                style={{ borderColor: "var(--accent)", borderTopColor: "transparent" }}
              />
              <span>Docking native WebView2 ({account.user_agent_mode} · {account.profile_dir_key})...</span>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
