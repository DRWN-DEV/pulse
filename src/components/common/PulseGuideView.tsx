import React, { useMemo, useState } from "react";
import { motion } from "motion/react";
import {
  BookOpen,
  Brain,
  Check,
  Clapperboard,
  Copy,
  Cpu,
  Gauge,
  Globe,
  Keyboard,
  Mic,
  MousePointerClick,
  Play,
  Radar,
  Search,
  Sparkles,
  Terminal,
  Trash2,
  Users,
  Workflow,
  Zap,
} from "lucide-react";
import { springs } from "../../lib/motion";
import { useDarwinChat } from "../../store/DarwinChatContext";
import { usePulse } from "../../store/PulseContext";
import type { AppSection } from "../../types";

interface PromptRecipe {
  id: string;
  label: string;
  prompt: string;
  tools: string;
  note: string;
}

interface GuidePillar {
  id: string;
  title: string;
  tagline: string;
  accent: string;
  section?: AppSection;
  sectionLabel?: string;
  icon: React.ReactNode;
  highlights: string[];
  prompts: PromptRecipe[];
}

const PILLARS: GuidePillar[] = [
  {
    id: "darwin-research",
    title: "DARWIN Brain & Deep Research",
    tagline: "3D Constellations, OpenClaw + Native Rust Web Dossiers, & Structured Knowledge Vault",
    accent: "#22D3EE",
    section: "darwin",
    sectionLabel: "Open DARWIN",
    icon: <Brain className="w-4 h-4" />,
    highlights: [
      "Say or type \"Open Deep Research\" or \"Do a deep research about <topic>\" — DARWIN visibly opens Deep Research, streams live multi-source progress (Web, News, Reddit, arXiv, GitHub, HN, Wikipedia + OpenClaw), and absorbs verified stars into your 3D Constellation.",
      "Click any star in the 3D Galaxy to isolate it and its synaptic neighborhood; double-click or inspect to edit concepts & manual links.",
      "In DARWIN → Knowledge Vault, delete individual stars, clear an entire Domain/Folder/Tier in one click, or clear the entire Vault (recoverable Trash or permanent wipe).",
      "Run Evolution Cycles to cross-pollinate ideas across Tasks, Storyboards, Trends, Notes & Research into high-leverage synthesis stars.",
    ],
    prompts: [
      {
        id: "p-deep-research",
        label: "Run Live Deep Research Dossier",
        prompt: "Do a deep research about local AI quantization and NVFP4 inference speedups in 2026",
        tools: "pulse_deep_research",
        note: "Opens DARWIN → Deep Research visibly, streams sources & absorbs into 3D Brain.",
      },
      {
        id: "p-briefing",
        label: "Executive Command Briefing",
        prompt: "Give me an executive briefing across my overdue tasks, top rising trends, recent research, and DARWIN brain health.",
        tools: "pulse_darwin_briefing",
        note: "Synthesizes live workspace telemetry in one pass.",
      },
      {
        id: "p-vault-clean",
        label: "Audit & Clean Vault Clutter",
        prompt: "Audit my DARWIN Knowledge Vault for duplicate or low-signal stars and clean up duplicates safely to Trash.",
        tools: "pulse_darwin_discard",
        note: "Recoverable via DARWIN Trash Bin at any time.",
      },
    ],
  },
  {
    id: "voice-jarvis",
    title: "Live Voice Link & Full-PC Control",
    tagline: "0 MB VRAM WebRTC AEC3 Barge-In, Kyutai Pocket TTS, Pulse-NOCA & Windows UIA",
    accent: "#34D399",
    section: "darwin",
    sectionLabel: "Voice Bar in DARWIN",
    icon: <Mic className="w-4 h-4" />,
    highlights: [
      "100% CPU-Only Voice Link (0 MB GPU VRAM): NVIDIA Parakeet ASR + Silero VAD + Google WebRTC AEC3 + WASAPI System Loopback lets you speak naturally over speakers and interrupt DARWIN mid-sentence.",
      "Automatic Tab Waking & Opening: ask DARWIN to read, click, or type inside a hibernated Browser tab or Social Space — Pulse-NOCA wakes or opens the tab automatically before acting.",
      "Full-PC Windows Control: launch any app, snap/maximize/close windows, adjust volume/media, take screenshots, manage files safely to Recycle Bin, run shell commands, or click inside ANY Windows desktop app via UI Automation.",
      "Zero fake confirmations: DARWIN verifies every click/action honestly and reports visible on-screen candidates if a label isn't found.",
    ],
    prompts: [
      {
        id: "p-wake-browser",
        label: "Wake Tab & Search Live",
        prompt: "Open Pulse Browser and search for the latest Rust Tauri v2 performance tips",
        tools: "pulse_browser_open · pulse_wake_or_open_tab",
        note: "Wakes or opens a live Rust WebView2 tab automatically.",
      },
      {
        id: "p-os-vitals",
        label: "Check Live PC Hardware Vitals",
        prompt: "Check my PC system vitals including CPU, RAM, and running windows.",
        tools: "pulse_os_system_control",
        note: "0 MB VRAM native Windows telemetry.",
      },
      {
        id: "p-noca-browse",
        label: "Live Browse News & Viral Hooks",
        prompt: "Browse the internet and gather breaking AI creator tools news with viral content hooks into DARWIN.",
        tools: "pulse_noca_browse_and_gather",
        note: "Combines live browser extraction + multi-source news & Reddit discussions.",
      },
    ],
  },
  {
    id: "trends-browser",
    title: "Customizable Trends Radar & Ad-Free Browser",
    tagline: "Calibrated Source Momentum, Honest Velocity Deltas, Custom Radar Presets & Rust Ad-Block",
    accent: "#06B6D4",
    section: "trends",
    sectionLabel: "Open Trends Radar",
    icon: <Radar className="w-4 h-4" />,
    highlights: [
      "Accurate Cross-Source Normalization: engagement across Wikipedia, Hacker News, GitHub, Reddit, Google Trends, arXiv, HuggingFace, Product Hunt & Bluesky is calibrated on a fair 0–100 scale with real age decay and zero fabricated first-seen surge percentages.",
      "Deep Radar Customization: open Customize Radar to switch 1-click presets (AI Builder, Viral Creator, Dev & OSS), set Time Window (12h–7d), Min Momentum, Min Source Convergence, Exclude Keywords, Source Weight Multipliers (0.5×–2.0×), and DARWIN Auto-Absorb Quality Gates.",
      "1-Click Trend → Deep Research: click Deep Research on any rising cluster to jump straight into DARWIN Deep Research and run a full cited dossier automatically.",
      "Native Rust WebView2 Browser: compiled Rust ad/tracker blocker, Reader Mode, Force Dark, idle RAM hibernation (auto-woken by AI on demand), and live DOM + headless scraper.",
    ],
    prompts: [
      {
        id: "p-trend-sweep",
        label: "Run Fresh Trends Sweep",
        prompt: "Run a fresh Trends Radar sweep and tell me the top 3 highest-convergence breakout topics right now.",
        tools: "pulse_run_trend_sweep · pulse_list_trends",
        note: "Collects live feeds concurrently and updates DARWIN automatically.",
      },
      {
        id: "p-trend-to-kit",
        label: "Trend → Storyboard + Captions",
        prompt: "Pick my top breakout trend right now and turn it into a 5-scene connected Storyboard with TikTok, YouTube, and X captions.",
        tools: "pulse_list_trends · pulse_darwin_content_studio",
        note: "Creates non-overlapping connected scenes + staged drafts in one turn.",
      },
    ],
  },
  {
    id: "plan-studio",
    title: "Plan Chamber & Creative Storyboard Studio",
    tagline: "Inbox, Today, Calendar, Goals/OKRs, Scratchpad, Video Intelligence & Connected Storyboards",
    accent: "#38BDF8",
    section: "storyboard",
    sectionLabel: "Open Storyboard",
    icon: <Clapperboard className="w-4 h-4" />,
    highlights: [
      "Natural-language task capture everywhere (Ctrl+Shift+Space from ANY Windows app): parse dates, 24h times, priorities, tags, and recurrences automatically.",
      "Connected Spatial Storyboards: DARWIN generates structured, non-overlapping scene grids wired with flow arrows (Hook → Proof → Twist → B-Roll → CTA) and syncs scenes directly into Today tasks.",
      "FFmpeg + Whisper Video Intelligence: drop any clip to extract keyframes, 3×3 contact sheets, audio loudness telemetry, transcripts, and platform-tailored captions.",
      "Caption Vault & Clipboard Vault: stage multi-platform captions alongside your Social Spaces Split-View for 1-click posting.",
    ],
    prompts: [
      {
        id: "p-schedule-today",
        label: "Auto Time-Block Today",
        prompt: "Review my open Today & Inbox tasks and build a realistic time-blocked schedule for today.",
        tools: "pulse_list_tasks · pulse_create_schedule",
        note: "Respects exact calendar dates and priorities.",
      },
      {
        id: "p-storyboard-gen",
        label: "Generate 5-Scene Connected Reel",
        prompt: "Create a 5-scene 9:16 storyboard called 'Pulse 3.1 Launch' with connected scene arrows and save a TikTok caption draft.",
        tools: "pulse_generate_storyboard · pulse_create_content_draft",
        note: "Auto-laid out with zero overlapping cards.",
      },
    ],
  },
  {
    id: "social-automations",
    title: "Multi-Account Socials, Automations & MCP Hub",
    tagline: "Isolated Persistent WebView2 Profiles, 3-Lane Rust Flows & 73-Tool Bidirectional MCP",
    accent: "#A78BFA",
    section: "social",
    sectionLabel: "Open Social Spaces",
    icon: <Users className="w-4 h-4" />,
    highlights: [
      "Physically Isolated Native WebView2 Profiles: stay persistently logged into multiple TikTok, Telegram, Instagram, X, YouTube & LinkedIn accounts across restarts and updates — with native OAuth popups, Focus Shield, Feed Blocker, and Split-View Captions.",
      "3-Lane Tokio Automations: LOCAL (<10ms Rust/SQLite/OS), LOCAL AI (VRAM-safe serialized lane), and CLOUD / MCP (parallel async pool) with Cron, Folder Watch, Clipboard, Event Bus, Webhook, and Studio Review gates.",
      "73-Tool Bidirectional MCP OS: connect external agents (Antigravity, Claude Desktop, Cursor) to http://127.0.0.1:41937/mcp or pulse.exe --mcp-stdio, AND attach external stdio/HTTP MCP servers inside Pulse.",
    ],
    prompts: [
      {
        id: "p-open-social",
        label: "Switch to Social Space",
        prompt: "Open my Social Spaces and list my saved caption drafts ready to publish.",
        tools: "pulse_switch_workspace · pulse_list_drafts",
        note: "Wakes the native WebView2 profile automatically.",
      },
      {
        id: "p-build-auto",
        label: "Create Scheduled Automation",
        prompt: "Build an automation that runs every morning at 09:00 to sweep Trends Radar and summarize the top 3 topics into a Scratchpad note.",
        tools: "build_or_edit_automation",
        note: "Saves straight into DARWIN → Automations.",
      },
    ],
  },
];

const SHORTCUTS = [
  { keys: "Ctrl + Shift + Space", label: "Global Quick Capture (from ANY Windows app)" },
  { keys: "Ctrl + K", label: "Universal Command Palette (search, jump, browse)" },
  { keys: "F1", label: "Open Pulse Guide & DARWIN Prompt Playbook" },
  { keys: "D / L", label: "DARWIN 3D Constellations, AI Chat & Voice Link" },
  { keys: "Y / G", label: "Trends Radar (Y) · Pulse Browser (G)" },
  { keys: "1 – 8", label: "Inbox · Today · Week · Month · Goals · Storyboard · Captions · Clipboard" },
  { keys: "W / M", label: "Automations Engine (W) · MCP Protocol Hub (M)" },
  { keys: "Ctrl + \\", label: "Collapse / Expand Contextual Left Drawer (Zen Stage)" },
];

const PERF_PROFILES = [
  {
    id: "full_potential" as const,
    label: "Full Potential",
    badge: "MAX SPEED",
    color: "#22D3EE",
    desc: "Unlocks full CPU batch threads, 2048/512 GPU prefill batching when VRAM permits, high OS scheduler priority, up to 128 MB SQLite RAM cache + 512 MB mmap, and max parallel Trends/Research sweeps.",
  },
  {
    id: "balanced" as const,
    label: "Balanced",
    badge: "DAILY",
    color: "#34D399",
    desc: "Smooth high-performance profile with moderate RAM page cache, balanced thread priority, and strong multi-source concurrency.",
  },
  {
    id: "eco" as const,
    label: "Eco / Battery",
    badge: "QUIET",
    color: "#FBBF24",
    desc: "Lower background concurrency, conservative SQLite cache, and normal process priority for silent battery life on laptops.",
  },
];

export const PulseGuideView: React.FC = () => {
  const { settings, updateSettings, setSection, pushToast, builtinMcp, localLlmStatus } = usePulse();
  const { sendPrompt } = useDarwinChat();
  const [search, setSearch] = useState("");
  const [activePillarId, setActivePillarId] = useState<string>("all");
  const [copiedId, setCopiedId] = useState<string | null>(null);

  const currentPerfMode = settings.performance_mode ?? "full_potential";

  const filteredPillars = useMemo(() => {
    const q = search.trim().toLowerCase();
    return PILLARS.filter((p) => {
      if (activePillarId !== "all" && p.id !== activePillarId) return false;
      if (!q) return true;
      return (
        p.title.toLowerCase().includes(q) ||
        p.tagline.toLowerCase().includes(q) ||
        p.highlights.some((h) => h.toLowerCase().includes(q)) ||
        p.prompts.some(
          (pr) =>
            pr.label.toLowerCase().includes(q) ||
            pr.prompt.toLowerCase().includes(q) ||
            pr.tools.toLowerCase().includes(q)
        )
      );
    });
  }, [search, activePillarId]);

  const handleCopyPrompt = (id: string, text: string) => {
    void navigator.clipboard.writeText(text);
    setCopiedId(id);
    pushToast("Prompt copied to clipboard!", "success");
    window.setTimeout(() => setCopiedId((cur) => (cur === id ? null : cur)), 1600);
  };

  const handleRunInDarwin = (prompt: string) => {
    setSection("darwin");
    window.setTimeout(() => {
      void sendPrompt(prompt);
    }, 80);
  };

  return (
    <div className="h-full w-full overflow-y-auto px-6 py-5 space-y-6">
      {/* HERO HEADER */}
      <motion.div
        initial={{ opacity: 0, y: 8 }}
        animate={{ opacity: 1, y: 0 }}
        transition={springs.snappy}
        className="p-5 rounded-2xl border relative overflow-hidden"
        style={{
          background:
            "linear-gradient(135deg, rgba(6, 182, 212, 0.14), rgba(16, 185, 129, 0.08) 55%, rgba(15, 23, 42, 0.6))",
          borderColor: "rgba(34, 211, 238, 0.28)",
        }}
      >
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div className="space-y-1.5 max-w-2xl">
            <div className="inline-flex items-center gap-2 px-2.5 py-0.5 rounded-full text-[10.5px] font-bold uppercase tracking-wider bg-cyan-500/15 text-cyan-300 border border-cyan-400/30">
              <BookOpen className="w-3 h-3" />
              Pulse Command OS · Interactive Field Guide &amp; DARWIN Playbook
            </div>
            <h1 className="text-xl font-bold tracking-tight">
              Everything Pulse &amp; DARWIN Can Do — Click Any Prompt to Run It Live
            </h1>
            <p className="text-[12.5px] leading-relaxed" style={{ color: "var(--text-secondary)" }}>
              Master all 5 Chambers, {builtinMcp?.exposed_tools ?? 73} native Pulse &amp; Windows OS tools,
              full-duplex Voice Link, live Deep Research, customizable Trends Radar, automatic tab waking,
              and hardware Full Potential tuning from one unified playbook.
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-2 text-[11px] font-mono">
            <span className="px-2.5 py-1 rounded-xl border border-cyan-400/30 bg-cyan-500/10 text-cyan-200 flex items-center gap-1.5">
              <Sparkles className="w-3.5 h-3.5 text-cyan-400" />
              {builtinMcp?.exposed_tools ?? 73} Native Tools
            </span>
            <span className="px-2.5 py-1 rounded-xl border border-emerald-400/30 bg-emerald-500/10 text-emerald-200 flex items-center gap-1.5">
              <Cpu className="w-3.5 h-3.5 text-emerald-400" />
              {localLlmStatus?.state === "ready" ? `GPU Ready · ${localLlmStatus.active_model_name ?? "Local"}` : "Local GPU + 9 Cloud APIs"}
            </span>
          </div>
        </div>

        {/* Search + Pillar Filter Strip */}
        <div className="mt-4 flex flex-wrap items-center gap-2">
          <div
            className="flex items-center gap-2 h-9 px-3 rounded-xl border flex-1 min-w-[220px] max-w-md"
            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
          >
            <Search className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
            <input
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Search capabilities, tools, or DARWIN prompts (e.g. deep research, wake tab, vault)..."
              className="w-full bg-transparent text-[12px] outline-none"
            />
          </div>
          <div className="flex flex-wrap items-center gap-1">
            <button
              type="button"
              onClick={() => setActivePillarId("all")}
              className={`px-2.5 py-1.5 rounded-xl text-[11px] font-semibold cursor-pointer border transition-colors ${
                activePillarId === "all"
                  ? "bg-cyan-500/20 text-cyan-200 border-cyan-400/40"
                  : "border-transparent hover:bg-white/5"
              }`}
              style={{ color: activePillarId === "all" ? undefined : "var(--text-muted)" }}
            >
              All Chapters
            </button>
            {PILLARS.map((p) => (
              <button
                key={p.id}
                type="button"
                onClick={() => setActivePillarId(p.id)}
                className={`px-2.5 py-1.5 rounded-xl text-[11px] font-semibold cursor-pointer border transition-colors ${
                  activePillarId === p.id
                    ? "bg-cyan-500/20 text-cyan-200 border-cyan-400/40"
                    : "border-transparent hover:bg-white/5"
                }`}
                style={{ color: activePillarId === p.id ? undefined : "var(--text-muted)" }}
              >
                {p.title.split("&")[0].trim()}
              </button>
            ))}
          </div>
        </div>
      </motion.div>

      {/* HARDWARE FULL POTENTIAL ENGINE SWITCHER */}
      <section
        className="p-4 rounded-2xl border space-y-3"
        style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Gauge className="w-4 h-4 text-cyan-400" />
            <h2 className="text-[13.5px] font-bold">Hardware Performance Engine</h2>
            <span className="text-[11px]" style={{ color: "var(--text-muted)" }}>
              Adapts dynamically to your exact CPU cores, RAM, and GPU VRAM (zero hardcoded presets)
            </span>
          </div>
          <span className="text-[10.5px] font-mono px-2 py-0.5 rounded-lg bg-cyan-500/15 text-cyan-300 border border-cyan-400/30">
            Active: {currentPerfMode.replace("_", " ").toUpperCase()}
          </span>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-3 gap-2.5">
          {PERF_PROFILES.map((prof) => {
            const active = currentPerfMode === prof.id;
            return (
              <button
                key={prof.id}
                type="button"
                onClick={async () => {
                  await updateSettings({ performance_mode: prof.id });
                  pushToast(
                    `Hardware Performance Engine set to ${prof.label} (SQLite RAM cache & concurrency tuned live; restart Local LLM if loaded to apply batching).`,
                    "success"
                  );
                }}
                className="p-3 rounded-xl border text-left cursor-pointer transition-all"
                style={{
                  backgroundColor: active ? `${prof.color}16` : "var(--bg-canvas)",
                  borderColor: active ? prof.color : "var(--border-subtle)",
                }}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[12.5px] font-bold flex items-center gap-1.5">
                    <Zap className="w-3.5 h-3.5" style={{ color: prof.color }} />
                    {prof.label}
                  </span>
                  <span
                    className="text-[9.5px] font-mono font-bold px-1.5 py-0.5 rounded-md"
                    style={{ backgroundColor: `${prof.color}22`, color: prof.color }}
                  >
                    {prof.badge}
                  </span>
                </div>
                <p className="text-[11px] leading-relaxed mt-1.5" style={{ color: "var(--text-secondary)" }}>
                  {prof.desc}
                </p>
              </button>
            );
          })}
        </div>
      </section>

      {/* INTERACTIVE CAPABILITY PILLARS & TRY-IT PROMPTS */}
      <div className="grid grid-cols-1 xl:grid-cols-2 gap-4">
        {filteredPillars.map((pillar) => (
          <section
            key={pillar.id}
            className="p-4 rounded-2xl border flex flex-col gap-3.5"
            style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
          >
            <div className="flex items-start justify-between gap-3">
              <div className="flex items-center gap-2.5">
                <div
                  className="w-9 h-9 rounded-xl flex items-center justify-center shrink-0"
                  style={{
                    backgroundColor: `${pillar.accent}1f`,
                    color: pillar.accent,
                    border: `1px solid ${pillar.accent}40`,
                  }}
                >
                  {pillar.icon}
                </div>
                <div>
                  <h3 className="text-[14px] font-bold">{pillar.title}</h3>
                  <p className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                    {pillar.tagline}
                  </p>
                </div>
              </div>

              {pillar.section && (
                <button
                  type="button"
                  onClick={() => setSection(pillar.section!)}
                  className="px-2.5 py-1 rounded-xl border text-[11px] font-semibold shrink-0 cursor-pointer hover:bg-white/5 transition-colors"
                  style={{ borderColor: `${pillar.accent}45`, color: pillar.accent }}
                >
                  {pillar.sectionLabel ?? "Open"}
                </button>
              )}
            </div>

            <ul className="space-y-1.5 text-[11.5px] leading-relaxed" style={{ color: "var(--text-secondary)" }}>
              {pillar.highlights.map((item, idx) => (
                <li key={idx} className="flex items-start gap-2">
                  <span
                    className="w-1.5 h-1.5 rounded-full mt-1.5 shrink-0"
                    style={{ backgroundColor: pillar.accent }}
                  />
                  <span>{item}</span>
                </li>
              ))}
            </ul>

            <div className="pt-2 border-t space-y-2 mt-auto" style={{ borderColor: "var(--border-subtle)" }}>
              <div className="text-[10px] font-bold uppercase tracking-wider flex items-center gap-1.5" style={{ color: "var(--text-muted)" }}>
                <Terminal className="w-3 h-3 text-cyan-400" />
                Try These Prompts Directly in DARWIN
              </div>
              {pillar.prompts.map((pr) => (
                <div
                  key={pr.id}
                  className="p-2.5 rounded-xl border space-y-1.5"
                  style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[11.5px] font-semibold">{pr.label}</span>
                    <span className="text-[9.5px] font-mono text-cyan-300/80 truncate max-w-[180px]">
                      {pr.tools}
                    </span>
                  </div>
                  <p className="text-[11.5px] italic text-cyan-100/90 leading-snug">
                    &ldquo;{pr.prompt}&rdquo;
                  </p>
                  <div className="flex items-center justify-between gap-2 pt-0.5">
                    <span className="text-[10px]" style={{ color: "var(--text-muted)" }}>
                      {pr.note}
                    </span>
                    <div className="flex items-center gap-1 shrink-0">
                      <button
                        type="button"
                        onClick={() => handleCopyPrompt(pr.id, pr.prompt)}
                        className="px-2 py-1 rounded-lg border text-[10px] font-medium flex items-center gap-1 cursor-pointer hover:bg-white/5"
                        style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                      >
                        {copiedId === pr.id ? (
                          <Check className="w-3 h-3 text-emerald-400" />
                        ) : (
                          <Copy className="w-3 h-3" />
                        )}
                        {copiedId === pr.id ? "Copied" : "Copy"}
                      </button>
                      <button
                        type="button"
                        onClick={() => handleRunInDarwin(pr.prompt)}
                        className="px-2.5 py-1 rounded-lg text-[10px] font-semibold flex items-center gap-1 cursor-pointer"
                        style={{
                          backgroundColor: `${pillar.accent}24`,
                          color: pillar.accent,
                          border: `1px solid ${pillar.accent}50`,
                        }}
                      >
                        <Play className="w-2.5 h-2.5 fill-current" />
                        Run in DARWIN
                      </button>
                    </div>
                  </div>
                </div>
              ))}
            </div>
          </section>
        ))}
      </div>

      {/* QUICK POWER CHEATSHEET: SHORTCUTS + SPECIAL TOOLS */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4 pb-4">
        <section
          className="p-4 rounded-2xl border space-y-3"
          style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
        >
          <div className="flex items-center gap-2 text-[13px] font-bold">
            <Keyboard className="w-4 h-4 text-cyan-400" />
            Essential Keyboard Shortcuts
          </div>
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
            {SHORTCUTS.map((sc) => (
              <div
                key={sc.keys}
                className="p-2.5 rounded-xl border flex items-start justify-between gap-2"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
              >
                <span className="text-[11px]" style={{ color: "var(--text-secondary)" }}>
                  {sc.label}
                </span>
                <kbd className="px-1.5 py-0.5 rounded-md bg-white/8 border border-white/15 font-mono text-[10px] text-cyan-200 shrink-0">
                  {sc.keys}
                </kbd>
              </div>
            ))}
          </div>
        </section>

        <section
          className="p-4 rounded-2xl border space-y-3"
          style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
        >
          <div className="flex items-center gap-2 text-[13px] font-bold">
            <MousePointerClick className="w-4 h-4 text-emerald-400" />
            Power Workflows &amp; Safety Architecture
          </div>
          <div className="space-y-2 text-[11.5px] leading-relaxed" style={{ color: "var(--text-secondary)" }}>
            <div className="p-2.5 rounded-xl border flex items-start gap-2.5" style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}>
              <Globe className="w-4 h-4 text-cyan-400 shrink-0 mt-0.5" />
              <div>
                <div className="font-semibold text-slate-100">Auto-Wake Hibernated Tabs</div>
                Pulse sleeps idle Browser &amp; Social tabs to save RAM, and automatically wakes or opens them whenever DARWIN or NOCA needs to inspect, click, or type inside them.
              </div>
            </div>
            <div className="p-2.5 rounded-xl border flex items-start gap-2.5" style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}>
              <Trash2 className="w-4 h-4 text-rose-400 shrink-0 mt-0.5" />
              <div>
                <div className="font-semibold text-slate-100">Safe Vault Section &amp; Full Cleanup</div>
                Clear any Domain, Folder, Tier, or the entire DARWIN Knowledge Vault with 2-step choice: Move to recoverable Trash or Delete Permanently — also available via voice/chat (`pulse_darwin_discard`).
              </div>
            </div>
            <div className="p-2.5 rounded-xl border flex items-start gap-2.5" style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}>
              <Workflow className="w-4 h-4 text-violet-400 shrink-0 mt-0.5" />
              <div>
                <div className="font-semibold text-slate-100">100% Local-First Sovereignty</div>
                SQLite WAL + FTS5 + `sqlite-vec` stay on your machine, cloud API keys live in Windows Credential Manager, and external AI hosts can pair over MCP on `127.0.0.1:41937/mcp`.
              </div>
            </div>
          </div>
        </section>
      </div>
    </div>
  );
};
