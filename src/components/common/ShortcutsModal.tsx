import React from "react";
import { AnimatePresence, motion } from "motion/react";
import { Keyboard, X } from "lucide-react";
import { backdropVariants, modalVariants } from "../../lib/motion";
import { usePulse } from "../../store/PulseContext";

const SHORTCUTS = [
  { keys: ["Ctrl", "K"], desc: "Open Command Palette & Natural Language Quick Capture" },
  { keys: ["Ctrl", "\\"], desc: "Toggle Zen Stage Mode (fold/expand contextual sidebar)" },
  { keys: ["Ctrl", "Shift", "Space"], desc: "Global OS-wide Quick Capture (works from any app)" },
  { keys: ["N"], desc: "Quick-add new task via Command Palette" },
  { keys: ["1"], desc: "Jump to Inbox Triage" },
  { keys: ["2"], desc: "Jump to Today Command View" },
  { keys: ["3"], desc: "Jump to This Week 7-Day Kanban" },
  { keys: ["4"], desc: "Jump to This Month Calendar" },
  { keys: ["5"], desc: "Jump to Quarterly & Yearly Goals (OKRs)" },
  { keys: ["6"], desc: "Jump to Storyboard Studio (Infinite Canvas + Animatic)" },
  { keys: ["7"], desc: "Jump to Content Drafts & Caption Vault" },
  { keys: ["8"], desc: "Jump to Rust Clipboard History Vault" },
  { keys: ["9", "/", "G"], desc: "Jump to Pulse Browser (Ad-Free Web & Trend Scraper)" },
  { keys: ["Y"], desc: "Jump to Autonomous Trends Radar Dashboard" },
  { keys: ["D"], desc: "Jump to DARWIN 3D Living Constellations & Cortex" },
  { keys: ["Ctrl", "T"], desc: "New Tab (inside Pulse Browser)" },
  { keys: ["Ctrl", "W"], desc: "Close Tab (inside Pulse Browser)" },
  { keys: ["Ctrl", "L"], desc: "Focus Omnibox URL/Search bar (inside Pulse Browser)" },
  { keys: ["Ctrl", "F"], desc: "Find in Page (inside Pulse Browser)" },
  { keys: ["R"], desc: "Open Reminders & Upcoming Schedule Radar (pinpoint any reminder)" },
  { keys: ["T"], desc: "Launch 60-Second Zero-Decision Triage Deck (Inbox & Overdue)" },
  { keys: ["B"], desc: "Summon Global Floating Quick-Capture Bar" },
  { keys: ["F"], desc: "Toggle Focus Shield (lock & mute all social spaces)" },
  { keys: ["L"], desc: "Jump to DARWIN · AI Core Studio (Local GPU & Cloud APIs)" },
  { keys: ["W"], desc: "Jump to DARWIN · Automations Studio" },
  { keys: ["M"], desc: "Jump to DARWIN · MCP Protocol Hub" },
  { keys: ["A"], desc: "Toggle Pulse AI & MCP Command Drawer" },
  { keys: ["?"], desc: "Show this Keyboard Shortcuts cheatsheet" },
  { keys: ["Esc"], desc: "Close any open modal, palette, or drawer" },
];

export const ShortcutsModal: React.FC = () => {
  const { shortcutsOpen, setShortcutsOpen } = usePulse();

  return (
    <AnimatePresence>
      {shortcutsOpen && (
        <motion.div
          variants={backdropVariants}
          initial="initial"
          animate="animate"
          exit="exit"
          className="fixed inset-0 z-50 flex items-center justify-center p-4"
          style={{ backgroundColor: "rgba(0,0,0,0.56)", backdropFilter: "blur(8px)" }}
          onClick={() => setShortcutsOpen(false)}
        >
          <motion.div
            variants={modalVariants}
            initial="initial"
            animate="animate"
            exit="exit"
            className="w-full max-w-md rounded-2xl border overflow-hidden"
            style={{
              backgroundColor: "var(--bg-elevated)",
              borderColor: "var(--border-strong)",
              boxShadow: "var(--shadow-elevated)",
            }}
            onClick={(e) => e.stopPropagation()}
          >
        <div
          className="px-5 py-4 border-b flex items-center justify-between"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          <div className="flex items-center gap-2">
            <Keyboard className="w-4 h-4" style={{ color: "var(--accent)" }} />
            <h2 className="text-sm font-semibold">Keyboard-First Shortcuts</h2>
          </div>
          <button onClick={() => setShortcutsOpen(false)} className="opacity-60 hover:opacity-100 cursor-pointer">
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-4 space-y-2 max-h-[65vh] overflow-y-auto">
          {SHORTCUTS.map((s) => (
            <div key={s.desc} className="flex items-center justify-between gap-3 py-1.5 text-xs">
              <span style={{ color: "var(--text-secondary)" }}>{s.desc}</span>
              <div className="flex items-center gap-1 shrink-0">
                {s.keys.map((k) => (
                  <kbd
                    key={k}
                    className="px-1.5 py-0.5 rounded-md border font-mono text-[10.5px]"
                    style={{
                      backgroundColor: "var(--bg-surface)",
                      borderColor: "var(--border-strong)",
                      color: "var(--text-primary)",
                    }}
                  >
                    {k}
                  </kbd>
                ))}
              </div>
            </div>
          ))}
        </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
