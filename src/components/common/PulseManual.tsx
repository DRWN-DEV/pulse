import React, { useMemo, useState } from "react";
import {
  BookOpen,
  Bot,
  Check,
  Clapperboard,
  Compass,
  Copy,
  Globe,
  Keyboard,
  Search,
  Shield,
  Sparkles,
  Workflow,
} from "lucide-react";
import { api } from "../../lib/tauri";

interface ManualSection {
  id: string;
  title: string;
  subtitle: string;
  icon: React.ReactNode;
  accent: string;
  items: {
    heading: string;
    body: string;
    example?: string;
    shortcut?: string;
  }[];
}

const MANUAL_SECTIONS: ManualSection[] = [
  {
    id: "layout",
    title: "Modular Workflow Rig & Custom Nodes",
    subtitle: "Lock, dock, hide, or detach nodes around DARWIN to match your exact workflow",
    icon: <Compass className="w-4 h-4" />,
    accent: "#6366F1",
    items: [
      {
        heading: "Anchored DARWIN + 7 Modular Nodes (Left Rail & Rig Canvas)",
        body: "DARWIN stays anchored as your beating heart while 7 independent nodes — Plan, Notes, Studio, Video Editor, Social, Radar, and Browser — can each be Locked (pinned across presets), Docked, Headless (automations/MCP only), or Detached (dormant, reclaiming WebView2 RAM while preserving 100% of SQLite data).",
      },
      {
        heading: "7 Built-In Workflow Presets + Custom Rigs",
        body: "Open Workflow Rig from the Left Rail or bottom Status Deck to switch between Full Pulse Command OS, Video Editor & Creator, AI Video Studio, Plan Only (Minimal Focus), Deep Research & Knowledge, Builder & Developer, and Social & Community Ops — or save your own custom node layout.",
      },
      {
        heading: "Zen Stage Mode",
        body: "Click the active Chamber icon again or press Ctrl+\\ to fold the sidebar completely so Video Editor, Storyboard, Calendar, DARWIN, or Social Spaces get nearly the full screen.",
        shortcut: "Ctrl + \\",
      },
      {
        heading: "Global Floating Quick-Capture (OS-Wide)",
        body: "Press Ctrl+Shift+Space from ANY app on Windows to summon the floating capture bar — add tasks, drop screenshots straight onto a storyboard, or fire AI/MCP commands without opening the main window.",
        shortcut: "Ctrl + Shift + Space",
      },
    ],
  },
  {
    id: "plan",
    title: "Tasks, Calendar & Deep Work",
    subtitle: "Multi-horizon planning with instant natural-language capture",
    icon: <Shield className="w-4 h-4" />,
    accent: "#06B6D4",
    items: [
      {
        heading: "Natural Language Quick Capture",
        body: "Type plain English in Today, Inbox, or Ctrl+K — Pulse parses dates, times, priority, effort, tags, and recurrence automatically into SQLite.",
        example: "Upload TikTok reel tomorrow 5pm 30m #content !high every week",
        shortcut: "Ctrl + K",
      },
      {
        heading: "Reminders Radar & Pinpoint Spotlight",
        body: "Click Radar in the top bar (or press R) to see overdue and upcoming timed reminders. Clicking Pinpoint jumps straight to that calendar day and spotlights the exact task.",
        shortcut: "R",
      },
      {
        heading: "60-Second Zero-Decision Triage Deck",
        body: "Press T to rapidly process Inbox and Overdue items one card at a time using keyboard-only actions (Schedule Today, Defer, Archive).",
        shortcut: "T",
      },
      {
        heading: "Focus Timer & Focus Shield",
        body: "Attach a Pomodoro or Flow timer to any task on Today. Focus Shield (F) locks and mutes all Social Spaces at the native WebView2 layer until you finish deep work.",
        shortcut: "F",
      },
    ],
  },
  {
    id: "studio",
    title: "Studio, Storyboards & Video Intelligence",
    subtitle: "Infinite visual canvas, PureRef pop-outs, and local AI video breakdown",
    icon: <Clapperboard className="w-4 h-4" />,
    accent: "#F59E0B",
    items: [
      {
        heading: "Canvas, Director Shot Sheet & NLE Beat Timeline",
        body: "Drag cards freely on the Storyboard canvas, connect scenes with animated Flow Connectors (drag from card ports), switch to Shot Sheet or NLE Timeline, and toggle 9:16 / 16:9 / 1:1 safe-zone overlays.",
      },
      {
        heading: "PureRef Always-on-Top Pop-Out Windows",
        body: "Detach any image, video, sketch, or script card into a borderless Always-on-Top OS window with adjustable opacity, click-through lock, and transparent draw-over annotations.",
      },
      {
        heading: "Sight + Sound Local Video Intelligence",
        body: "Drag and drop any .mp4/.mov clip into Storyboard (or Video Drawer). Pulse extracts scene-cut keyframes + 3x3 contact sheet via FFmpeg, transcribes audio locally with Whisper, and runs local Vision analysis to generate real hooks, pacing scores, and platform-specific captions.",
      },
      {
        heading: "AI Video Editing Space & Antigravity MCP Control",
        body: "Open the dedicated Video Editor node for a full multi-track timeline (Video Clips, Motion Graphics, Kinetic Texts, Audio/SFX, Markers), aspect-locked live composited preview, Micro-Element Inspector, bundled FFmpeg MP4 export, Local/Cloud AI prompt-to-edit bar, and 1-click Antigravity MCP control (http://127.0.0.1:41937/mcp).",
        example: "Add a kinetic hook 'Stop Scrolling', cyber neon color grade, top progress bar, and whoosh SFX at 0.3s",
      },
      {
        heading: "Reference Video Style Skill Studio & Drag-and-Drop Analyzer",
        body: "Drop any reference video in Style Skill Studio to extract micro-details (pacing, cuts/min, hook cuts, dominant color DNA, LUT preset, typography/motion grammar, storytelling beats, audio LUFS/WPM) into a reusable Style Skill Preset with inline reference video preview and an AI-optimized SKILL.md absorbed into DARWIN — or drop any clip into the Video Analyzer for instant 3x3 contact sheets, Whisper transcripts, and 1-click Send to Timeline + Auto-Captions.",
      },
      {
        heading: "Executable Storyboards (Run Board)",
        body: "Click Run Board to walk your wired Flow Connectors in topological order, compiling a full Director's Treatment note in Scratchpad and ready-to-post launch captions in Caption Vault.",
      },
    ],
  },
  {
    id: "social",
    title: "Multi-Account Social Spaces",
    subtitle: "Real persistent logins with isolated WebView2 profiles (zero iframe hacks)",
    icon: <Globe className="w-4 h-4" />,
    accent: "#F43F5E",
    items: [
      {
        heading: "Multiple Accounts Per Platform",
        body: "Hover any platform in the Social chamber (or click + Add Account in the top switcher bar) to create unlimited isolated accounts (e.g., TikTok Personal, TikTok Creator, IG Brand). Each gets its own EBWebView cookie/login container on disk.",
      },
      {
        heading: "Distraction-Free Feed Blocker & Mobile View",
        body: "Toggle No-Feed to hide algorithmic home feeds, Reels, Shorts, and trending sidebars while keeping DMs, uploads, and analytics visible. Toggle Desktop/Mobile User-Agent per tab.",
      },
      {
        heading: "Instant Frame Snip & Split-View",
        body: "Click Snip → Board to capture any social reference frame straight onto your active Storyboard. Toggle Split-View (Tasks, Captions, or Notes) beside any social account — Captions auto-link to that exact account.",
      },
      {
        heading: "Full Desktop Browser Mode (Telegram Web A / K & All Socials)",
        body: "Social Spaces enable native HTML5 drag-and-drop file uploads, clipboard access, microphone/camera/notifications/autoplay permissions, zoom hotkeys, autofill, context menus, and video fullscreen. Telegram includes a 1-click Web A / Web K switcher.",
      },
      {
        heading: "RAM Hibernation (Tab Sleep)",
        body: "Idle tabs auto-hibernate to 0 MB active RAM while keeping logins on disk. Up to 4 accounts stay warm for instant zero-reload switching; background tabs are automatically muted & paused.",
      },
    ],
  },
  {
    id: "browser",
    title: "Pulse Browser (Ad-Free Rust Web & Trend Scraper)",
    subtitle: "High-performance multi-tab Chromium WebView2 with compiled Rust Ad-Block & live analytics extraction",
    icon: <Compass className="w-4 h-4" />,
    accent: "#06B6D4",
    items: [
      {
        heading: "Compiled Rust Network Ad & Tracker Shield",
        body: "Blocks 260+ ad/tracker/popunder/miner domains and URL patterns natively at WebView2 WebResourceRequested before bytes download, plus cosmetic banner/cookie hiding and YouTube ad-skip. Choose Off, Standard, or Aggressive, pause per-site, or add custom blocked domains.",
        shortcut: "G",
      },
      {
        heading: "Dual-Engine Analytics & Trend Scraper + Historical Diffs",
        body: "Click Scrape & Trends on any webpage to extract metadata, headings, HTML tables, repeated cards, top keywords, prices/metrics, #hashtags, @handles, links, and images. Re-scraping the same URL computes a live Trend Diff showing newly added items and rising keywords.",
      },
      {
        heading: "1-Click Pulse Workflow Harmony",
        body: "Send any scrape straight into AI Studio (Analyze Trends), Scratchpad (Markdown brief indexed in semantic Brain), Caption Vault (pre-filled viral hook), Storyboard (screenshot or image pin), Today Tasks, or schedule a recurring Cron Trend Monitor Automation.",
      },
      {
        heading: "Full UI Customization",
        body: "Switch between Top Horizontal Tabs and Arc-Style Vertical Sidebar Tabs, pick your default Search Engine (Google, DuckDuckGo, Brave, Perplexity, YouTube, GitHub, Reddit, or Custom %s), inject Per-Domain Custom CSS, toggle Reader Mode or Force Dark, and tune idle RAM hibernation.",
      },
    ],
  },
  {
    id: "ai",
    title: "Local GPU AI & Cloud APIs (Full App Control)",
    subtitle: "Unrestricted workflow execution via Local AI (any GPU/CPU) or Gemini / Claude / ChatGPT / OpenRouter",
    icon: <Bot className="w-4 h-4" />,
    accent: "#10B981",
    items: [
      {
        heading: "Switch Engines Anytime (Local GPU or Cloud API)",
        body: "Run 100% locally on your GPU (Ornith-1.5 9B, Qwen 3.5, or any HuggingFace GGUF) OR configure API keys in Settings → AI & Cloud APIs for Google Gemini, Anthropic Claude, OpenAI ChatGPT, OpenRouter, DeepSeek, Groq, or local Ollama. Switch providers directly from AI Studio's top bar.",
      },
      {
        heading: "Full 87-Tool Workflow, B-Roll Scraper & Premiere Pro Video Editor Authority",
        body: "Both Local AI and Cloud APIs see your live Spatial World Map (including which Storyboard/Social/Tab is currently active) and can create, edit, bulk-clear, run autonomous multi-source Trend Sweeps, absorb & evolve DARWIN Brain constellations, or automate anything across Tasks, Schedules, Storyboards, Captions, Notes, Goals, Multi-Account Socials, Pulse Browser, Focus Shield, Clipboard, Presets, and external MCP tools.",
      },
      {
        heading: "Try These Real Commands",
        body: "Copy any prompt below into AI Studio or Co-Pilot Drawer (A):",
        example: "Clear all of my tasks in Today, This Week, and This Month",
      },
      {
        heading: "More Workflow Commands",
        body: "You can also manage Storyboards, Social Accounts, Schedules, and Automations directly:",
        example: "Delete my current storyboard and create a 5-scene 9:16 TikTok launch storyboard with flow arrows",
      },
      {
        heading: "DARWIN Live Voice Link · Pocket TTS + NVIDIA Parakeet-TDT (0 MB GPU VRAM)",
        body: "Click Voice in DARWIN's top bar, press Ctrl+Shift+V anywhere on Windows, or say \"Hey Darwin\" in Standby mode for ultra-accurate, emotionally expressive full-duplex voice powered by Kyutai Pocket TTS in native Rust (~60 ms streaming, mature expressive British RP voices, Dynamic Affective Prosody, 128 Hz Baritone Mastering DSP & Zero-Shot .wav/.mp3 Voice Cloning) paired with in-process NVIDIA Parakeet-TDT-0.6B-v2 CPU speech recognition (~6% WER, anti-aliased Studio Mic AGC/HPF, 320 ms pre-roll, human-paced Silero VAD). 100% CPU-only so GPU LLMs keep peak tok/s.",
        shortcut: "Ctrl + Shift + V",
      },
    ],
  },
  {
    id: "automations",
    title: "Native Rust Automations & MCP Engine",
    subtitle: "3-lane workflow automation + bidirectional MCP server/client",
    icon: <Workflow className="w-4 h-4" />,
    accent: "#8B5CF6",
    items: [
      {
        heading: "Three Isolated Execution Lanes",
        body: "LOCAL (sub-10ms Rust/SQLite/OS steps), LOCAL AI (single-lane VRAM-safe local model queue), and CLOUD / MCP (parallel async HTTP & external MCP pool). Enable Strict Local Mode on any workflow to block all cloud/network nodes.",
        shortcut: "W",
      },
      {
        heading: "7 Real Triggers + Template Variables",
        body: "Trigger flows via Manual/Hotkey, Cron Schedule, Pulse Event Bus, Windows Folder Watch, Clipboard Pattern, Local Authenticated Webhook, or MCP. Pass step data using {{trigger.file_path}} or {{steps.step_1.output}}.",
      },
      {
        heading: "Video Drop → Review & Social Publish",
        body: "Flows with an Approval Gate pause and open the Studio Taste Review modal so you can tweak platform hooks, captions, and hashtags before publishing/staging.",
      },
      {
        heading: "Pulse-NOCA Full App & WebView2 Control (0 MB VRAM)",
        body: "Ask DARWIN to observe any screen, open modals, click buttons, fill forms, select dropdowns, run multi-step UI batches, or interact inside active Pulse Browser & Social WebView2 tabs. Every action uses NVIDIA-NOCA observation binding (obs_id), highlights targets with a cyan Holographic Beacon, redacts passwords automatically, and stops instantly on ESC. Configure policy mode or connect external NOCA agents at http://127.0.0.1:41937/noca.",
        example: "http://127.0.0.1:41937/noca",
      },
      {
        heading: "Connect External AI Agents to Pulse MCP",
        body: "Pulse runs a built-in MCP server exposing all 87 native Pulse, Video Editor, B-Roll Scraper, Workflow Rig & Windows OS tools, 13 resources, and 5 prompts over Streamable HTTP (http://127.0.0.1:41937/mcp) or headless stdio (pulse.exe --mcp-stdio) for Antigravity, Claude Desktop, or Cursor. Press F1 anytime to open the full interactive Pulse Guide & DARWIN Prompt Playbook.",
        example: "http://127.0.0.1:41937/mcp",
        shortcut: "M",
      },
    ],
  },
  {
    id: "shortcuts",
    title: "Essential Shortcuts & Local Vault",
    subtitle: "Keyboard-first speed + encrypted local-first data storage",
    icon: <Keyboard className="w-4 h-4" />,
    accent: "#22D3EE",
    items: [
      {
        heading: "Core Navigation Hotkeys",
        body: "F1 Pulse Guide & Playbook · 1 Inbox · 2 Today · 3 Week · 4 Month · 5 Goals · 6 Storyboard · 7 Caption Vault · 8 Clipboard · Y Trends Radar · G Browser · D / L DARWIN (3D Constellations, Vault, Deep Research & Voice) · W Automations · M MCP Protocol · A Co-Pilot Drawer · ? All Shortcuts.",
      },
      {
        heading: "Local-First Privacy & Encrypted Vault",
        body: "All tasks, notes, boards, and automations live locally in SQLite WAL with FTS5 search. API keys and MCP tokens are stored in Windows Credential Manager. Export full ZIP or Markdown snapshots anytime from Vault & Backups.",
      },
      {
        heading: "Ed25519 Signed Auto-Updates",
        body: "Pulse silently checks DRWN-DEV/pulse GitHub Releases on launch and every 6 hours. When a newer version is published, click the green Update pill in the top bar (or Settings → General & Look → Check for Updates) to verify the cryptographic signature and update in place without losing any data.",
      },
    ],
  },
];

export const PulseManual: React.FC = () => {
  const [query, setQuery] = useState("");
  const [activeId, setActiveId] = useState<string>("all");
  const [copiedText, setCopiedText] = useState<string | null>(null);

  const filteredSections = useMemo(() => {
    const q = query.trim().toLowerCase();
    return MANUAL_SECTIONS.filter((sec) => activeId === "all" || sec.id === activeId)
      .map((sec) => {
        if (!q) return sec;
        const matchedItems = sec.items.filter(
          (it) =>
            it.heading.toLowerCase().includes(q) ||
            it.body.toLowerCase().includes(q) ||
            (it.example || "").toLowerCase().includes(q)
        );
        if (
          sec.title.toLowerCase().includes(q) ||
          sec.subtitle.toLowerCase().includes(q)
        ) {
          return sec;
        }
        return { ...sec, items: matchedItems };
      })
      .filter((sec) => sec.items.length > 0);
  }, [query, activeId]);

  const handleCopy = async (txt: string) => {
    await api.copyTextToClipboard(txt);
    setCopiedText(txt);
    window.setTimeout(() => setCopiedText(null), 1500);
  };

  return (
    <div className="space-y-4 text-xs">
      {/* Intro Banner + Search */}
      <div
        className="rounded-2xl border p-4 space-y-3"
        style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex items-start justify-between gap-3">
          <div className="space-y-0.5">
            <div className="text-sm font-semibold flex items-center gap-2">
              <BookOpen className="w-4 h-4" style={{ color: "var(--accent)" }} />
              Pulse Command OS — Complete Field Manual
            </div>
            <p className="text-[11px]" style={{ color: "var(--text-muted)" }}>
              Every hidden workflow, shortcut, AI command pattern, and MCP capability in one searchable guide.
            </p>
          </div>
          <span
            className="text-[10px] font-mono px-2 py-0.5 rounded-full shrink-0 flex items-center gap-1"
            style={{ backgroundColor: "var(--accent-soft)", color: "var(--accent-hover)" }}
          >
            <Sparkles className="w-2.5 h-2.5" /> 87 AI/MCP Tools
          </span>
        </div>

        <div
          className="flex items-center gap-2 px-3 py-2 rounded-xl border"
          style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
        >
          <Search className="w-3.5 h-3.5 opacity-60 shrink-0" />
          <input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search manual... (e.g., storyboard, multi-account, gemini, webhook, zen, mcp)"
            className="flex-1 bg-transparent outline-none text-xs"
          />
        </div>

        {/* Chapter Filter Pills */}
        <div className="flex flex-wrap gap-1.5">
          <button
            type="button"
            onClick={() => setActiveId("all")}
            className="px-2.5 py-1 rounded-lg border text-[10.5px] font-medium cursor-pointer transition-colors"
            style={{
              backgroundColor: activeId === "all" ? "var(--accent-soft)" : "var(--bg-canvas)",
              borderColor: activeId === "all" ? "var(--accent-border)" : "var(--border-subtle)",
              color: activeId === "all" ? "var(--accent-hover)" : "var(--text-secondary)",
            }}
          >
            All Chapters ({MANUAL_SECTIONS.length})
          </button>
          {MANUAL_SECTIONS.map((sec) => (
            <button
              key={sec.id}
              type="button"
              onClick={() => setActiveId(sec.id)}
              className="px-2.5 py-1 rounded-lg border text-[10.5px] font-medium cursor-pointer transition-colors"
              style={{
                backgroundColor: activeId === sec.id ? `${sec.accent}22` : "var(--bg-canvas)",
                borderColor: activeId === sec.id ? `${sec.accent}66` : "var(--border-subtle)",
                color: activeId === sec.id ? "var(--text-primary)" : "var(--text-secondary)",
              }}
            >
              {sec.title.split(" ")[0]}
            </button>
          ))}
        </div>
      </div>

      {/* Filtered Chapters */}
      {filteredSections.length === 0 ? (
        <div
          className="rounded-2xl border border-dashed p-8 text-center"
          style={{ borderColor: "var(--border-subtle)", color: "var(--text-muted)" }}
        >
          No manual sections matched &ldquo;{query}&rdquo;.
        </div>
      ) : (
        <div className="space-y-4">
          {filteredSections.map((sec) => (
            <section
              key={sec.id}
              className="rounded-2xl border p-4 space-y-3"
              style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
            >
              <div className="flex items-center gap-2.5">
                <span
                  className="w-7 h-7 rounded-xl flex items-center justify-center shrink-0"
                  style={{ backgroundColor: `${sec.accent}22`, color: sec.accent }}
                >
                  {sec.icon}
                </span>
                <div>
                  <h4 className="text-[13px] font-semibold leading-tight">{sec.title}</h4>
                  <p className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                    {sec.subtitle}
                  </p>
                </div>
              </div>

              <div className="grid grid-cols-1 gap-2">
                {sec.items.map((item) => (
                  <div
                    key={item.heading}
                    className="rounded-xl border p-3 space-y-1.5"
                    style={{
                      backgroundColor: "var(--bg-canvas)",
                      borderColor: "var(--border-subtle)",
                    }}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="font-semibold text-[12px]">{item.heading}</span>
                      {item.shortcut && (
                        <kbd
                          className="font-mono text-[10px] px-1.5 py-0.5 rounded-md border shrink-0"
                          style={{
                            backgroundColor: "var(--bg-surface)",
                            borderColor: "var(--border-strong)",
                            color: "var(--text-secondary)",
                          }}
                        >
                          {item.shortcut}
                        </kbd>
                      )}
                    </div>
                    <p
                      className="text-[11.5px] leading-relaxed"
                      style={{ color: "var(--text-secondary)" }}
                    >
                      {item.body}
                    </p>
                    {item.example && (
                      <div
                        className="mt-1.5 flex items-center justify-between gap-2 rounded-lg border px-2.5 py-1.5 font-mono text-[10.5px]"
                        style={{
                          backgroundColor: "var(--code-bg)",
                          borderColor: "var(--border-subtle)",
                          color: "var(--accent-hover)",
                        }}
                      >
                        <span className="truncate">{item.example}</span>
                        <button
                          type="button"
                          onClick={() => void handleCopy(item.example!)}
                          className="flex items-center gap-1 px-1.5 py-0.5 rounded hover:bg-white/10 cursor-pointer shrink-0 text-[10px]"
                          style={{ color: "var(--text-secondary)" }}
                        >
                          {copiedText === item.example ? (
                            <>
                              <Check className="w-3 h-3 text-emerald-400" /> Copied
                            </>
                          ) : (
                            <>
                              <Copy className="w-3 h-3" /> Copy
                            </>
                          )}
                        </button>
                      </div>
                    )}
                  </div>
                ))}
              </div>
            </section>
          ))}
        </div>
      )}
    </div>
  );
};
