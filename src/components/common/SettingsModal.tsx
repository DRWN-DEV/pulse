import React, { useEffect, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  Archive,
  BookOpen,
  Check,
  Cloud,
  Copy,
  Cpu,
  Crosshair,
  Download,
  FileDown,
  KeyRound,
  Mic,
  Palette,
  Play,
  PlugZap,
  RefreshCw,
  Shield,
  ShieldCheck,
  Sliders,
  Sparkles,
  Trash2,
  Upload,
  Volume2,
  X,
  Zap,
} from "lucide-react";
import { backdropVariants, modalVariants, springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type {
  AccentTheme,
  AppSettings,
  NocaAuditEntry,
  NocaConfig,
  NocaStatus,
  ThemeMode,
  VoiceConfig,
  VoiceInputDeviceInfo,
  VoiceMicTestResult,
  VoiceStatus,
} from "../../types";
import { HoloSelect, type HoloSelectOption } from "./HoloSelect";
import { PulseManual } from "./PulseManual";

type SettingsTab = "general" | "ai" | "vault" | "manual";
type AiProviderId = AppSettings["ai_provider"];

const ACCENTS: { id: AccentTheme; label: string; color: string }[] = [
  { id: "indigo", label: "Indigo Pulse", color: "#6366F1" },
  { id: "emerald", label: "Emerald Signal", color: "#10B981" },
  { id: "amber", label: "Amber Forge", color: "#F59E0B" },
  { id: "rose", label: "Rose Neon", color: "#F43F5E" },
  { id: "cyan", label: "Cyan Arc", color: "#06B6D4" },
];

const AI_PROVIDER_CATALOG: {
  id: AiProviderId;
  label: string;
  tagline: string;
  needsKey: boolean;
  needsEndpoint?: boolean;
  defaultEndpoint?: string;
  models: string[];
}[] = [
  {
    id: "local",
    label: "Local AI Engine",
    tagline: "Private on-device GGUF (NVIDIA, AMD, Intel, or CPU)",
    needsKey: false,
    models: ["Ornith-1.5 9B", "Qwen 3.5 9B", "Ternary-Bonsai-2.5 27B", "Qwen 3.5 14B", "Qwen 3.5 27B"],
  },
  {
    id: "gemini",
    label: "Google Gemini",
    tagline: "Fast frontier tool calling & huge context",
    needsKey: true,
    models: ["gemini-3.5-flash-lite", "gemini-3.8-flash", "gemini-2.5-flash", "gemini-2.5-pro"],
  },
  {
    id: "anthropic",
    label: "Anthropic Claude",
    tagline: "Top-tier agentic reasoning & writing",
    needsKey: true,
    models: ["claude-sonnet-5-6", "claude-opus-5-6", "claude-haiku-5-5", "claude-sonnet-4-20250514"],
  },
  {
    id: "openai",
    label: "OpenAI ChatGPT",
    tagline: "GPT-5, GPT-4.1 & o4-mini models",
    needsKey: true,
    models: ["gpt-5-mini", "gpt-5", "gpt-4.1-mini", "gpt-4.1", "o4-mini"],
  },
  {
    id: "openrouter",
    label: "OpenRouter",
    tagline: "100+ frontier & free models with one key",
    needsKey: true,
    defaultEndpoint: "https://openrouter.ai/api/v1/chat/completions",
    models: [
      "openrouter/free",
      "anthropic/claude-sonnet-5-6",
      "google/gemini-3.5-flash-lite",
      "openai/gpt-5-mini",
      "deepseek/deepseek-flash",
    ],
  },
  {
    id: "deepseek",
    label: "DeepSeek API",
    tagline: "Ultra-low-cost V4 reasoning & chat",
    needsKey: true,
    defaultEndpoint: "https://api.deepseek.com/v1/chat/completions",
    models: ["deepseek-chat", "deepseek-reasoner", "deepseek-flash", "deepseek-v4-pro"],
  },
  {
    id: "groq",
    label: "Groq Cloud",
    tagline: "Blazing-fast LPU inference",
    needsKey: true,
    defaultEndpoint: "https://api.groq.com/openai/v1/chat/completions",
    models: ["openai/gpt-oss-20b", "openai/gpt-oss-120b", "qwen/qwen3.8-27b"],
  },
  {
    id: "ollama",
    label: "Local Ollama",
    tagline: "Self-hosted Ollama server (no key)",
    needsKey: false,
    needsEndpoint: true,
    defaultEndpoint: "http://127.0.0.1:11434/v1/chat/completions",
    models: ["llama3.2", "qwen3:8b", "qwen2.5:14b"],
  },
  {
    id: "custom",
    label: "Custom OpenAI API",
    tagline: "Any OpenAI-compatible URL (LM Studio, vLLM, etc.)",
    needsKey: false,
    needsEndpoint: true,
    defaultEndpoint: "http://127.0.0.1:1234/v1/chat/completions",
    models: ["gpt-5-mini"],
  },
];

export const SettingsModal: React.FC = () => {
  const {
    settingsOpen,
    setSettingsOpen,
    settings,
    backups,
    localLlmStatus,
    updateSettings,
    refreshAll,
    refreshStudio,
    refreshLocalLlm,
    pushToast,
    appVersion,
    updateInfo,
    updateChecking,
    updateInstalling,
    checkForUpdates,
    setUpdateModalOpen,
  } = usePulse();

  const [activeTab, setActiveTab] = useState<SettingsTab>("general");
  const [apiKeyInput, setApiKeyInput] = useState("");
  const [savingKey, setSavingKey] = useState(false);
  const [testingConn, setTestingConn] = useState(false);
  const [connResult, setConnResult] = useState<{ ok: boolean; msg: string } | null>(null);
  const [configuredProviders, setConfiguredProviders] = useState<string[]>([]);
  const [liveModels, setLiveModels] = useState<string[]>([]);
  const [loadingLiveModels, setLoadingLiveModels] = useState(false);
  const [secretNames, setSecretNames] = useState<string[]>([]);
  const [newSecretName, setNewSecretName] = useState("");
  const [newSecretVal, setNewSecretVal] = useState("");
  const [exporting, setExporting] = useState(false);
  const [installingEngine, setInstallingEngine] = useState<string | null>(null);
  const [reloadingEngine, setReloadingEngine] = useState(false);
  const [voiceStatus, setVoiceStatus] = useState<VoiceStatus | null>(null);
  const [installingVoice, setInstallingVoice] = useState(false);
  const [installingSttTier, setInstallingSttTier] = useState<string | null>(null);
  const [modelsDirDraft, setModelsDirDraft] = useState("");
  const [previewingVoice, setPreviewingVoice] = useState(false);
  const [cloneVoiceName, setCloneVoiceName] = useState("");
  const [cloningVoice, setCloningVoice] = useState(false);
  const [installingJarvis, setInstallingJarvis] = useState(false);
  const [inputDevices, setInputDevices] = useState<VoiceInputDeviceInfo[]>([]);
  const [testingMic, setTestingMic] = useState(false);
  const [micTestResult, setMicTestResult] = useState<VoiceMicTestResult | null>(null);
  const [nocaStatus, setNocaStatus] = useState<NocaStatus | null>(null);
  const [nocaTesting, setNocaTesting] = useState(false);
  const [nocaTestSummary, setNocaTestSummary] = useState<string | null>(null);

  const POCKET_VOICE_OPTIONS: HoloSelectOption[] = [
    ...(voiceStatus?.jarvis_installed
      ? [
          {
            value: "jarvis_authentic",
            label: "J.A.R.V.I.S. Authentic — Paul Bettany Studio Master (HF 81dB SNR)",
            dotColor: "#22D3EE",
            meta: "Default",
          },
          {
            value: "jarvis_wry",
            label: "J.A.R.V.I.S. Wry Wit — Warm Velvet British RP (HF Studio)",
            dotColor: "#38BDF8",
            meta: "Studio",
          },
          {
            value: "jarvis_tactical",
            label: "J.A.R.V.I.S. Tactical — Crisp Command Briefing (HF Studio)",
            dotColor: "#34D399",
            meta: "81dB SNR",
          },
        ]
      : []),
    ...(voiceStatus?.custom_voices ?? []).map((cv) => ({
      value: `custom:${cv.id}`,
      label: `${cv.name} (Cloned)`,
      dotColor: "#C084FC",
      meta: `${cv.duration_secs.toFixed(1)}s WAV`,
    })),
    { value: "pocket_butler", label: "DARWIN Butler — Expressive British RP Actor", dotColor: "#22D3EE", meta: "UK-M" },
    { value: "pocket_theatrical", label: "British Storyteller — Dynamic Character", dotColor: "#F472B6", meta: "UK-M" },
    { value: "pocket_southern", label: "Southern Gentleman — Warm British RP", dotColor: "#34D399", meta: "UK-M" },
    { value: "pocket_warm_baritone", label: "Studio Baritone — Warm Resonant Narrator", dotColor: "#FB923C", meta: "Warm" },
    { value: "pocket_baritone", label: "Command Baritone — Deep British", dotColor: "#818CF8", meta: "UK-M" },
    { value: "pocket_london", label: "London Aide — Crisp RP British", dotColor: "#38BDF8", meta: "UK-M" },
    { value: "pocket_surrey", label: "Surrey Aristocrat — Poised British RP", dotColor: "#60A5FA", meta: "UK-M" },
    { value: "pocket_tactician", label: "Tactician — Measured Southern RP", dotColor: "#2DD4BF", meta: "UK-M" },
    { value: "pocket_javert", label: "Javert — Authoritative Theatrical", dotColor: "#F59E0B", meta: "Kyutai" },
    { value: "pocket_marius", label: "Marius — Warm Expressive Male", dotColor: "#A78BFA", meta: "Kyutai" },
    { value: "pocket_alba", label: "Alba — Crisp Studio Female", dotColor: "#67E8F9", meta: "Kyutai" },
  ];

  const KOKORO_VOICE_OPTIONS: HoloSelectOption[] = [
    { value: "bm_george", label: "George — Refined British Butler", dotColor: "#22D3EE", meta: "Default" },
    { value: "bm_daniel", label: "Daniel — Crisp British Tactician", dotColor: "#34D399", meta: "UK-M" },
    { value: "bm_lewis", label: "Lewis — Deep British Baritone", dotColor: "#38BDF8", meta: "UK-M" },
    { value: "bm_fable", label: "Fable — Warm British Narrator", dotColor: "#A78BFA", meta: "UK-M" },
    { value: "bf_emma", label: "Emma — Composed British Aide", dotColor: "#2DD4BF", meta: "UK-F" },
    { value: "bf_alice", label: "Alice — Clear British Executive", dotColor: "#67E8F9", meta: "UK-F" },
  ];

  const isPocketEngine = (voiceStatus?.config.tts_engine ?? "pocket") !== "kokoro";
  const selectedSttTier = voiceStatus?.config.stt_engine ?? "auto";
  const activeSttTier = voiceStatus?.active_stt_engine ?? "parakeet";
  const activeSttInstalled =
    (voiceStatus?.stt_tiers ?? []).some(
      (t) => t.id === activeSttTier && t.installed
    ) || Boolean(voiceStatus?.whisper_installed);
  const activeVoiceOptions = isPocketEngine ? POCKET_VOICE_OPTIONS : KOKORO_VOICE_OPTIONS;

  const VOICE_LANGUAGE_OPTIONS: HoloSelectOption[] = [
    { value: "auto", label: "Auto-Detect Language", dotColor: "#22D3EE", meta: "Auto" },
    { value: "en", label: "English", dotColor: "#34D399", meta: "EN" },
    { value: "es", label: "Spanish (Español)", dotColor: "#38BDF8", meta: "ES" },
    { value: "fr", label: "French (Français)", dotColor: "#38BDF8", meta: "FR" },
    { value: "de", label: "German (Deutsch)", dotColor: "#38BDF8", meta: "DE" },
    { value: "it", label: "Italian (Italiano)", dotColor: "#38BDF8", meta: "IT" },
    { value: "pt", label: "Portuguese (Português)", dotColor: "#38BDF8", meta: "PT" },
    { value: "nl", label: "Dutch (Nederlands)", dotColor: "#38BDF8", meta: "NL" },
    { value: "pl", label: "Polish (Polski)", dotColor: "#38BDF8", meta: "PL" },
    { value: "ja", label: "Japanese (日本語)", dotColor: "#A78BFA", meta: "JA" },
    { value: "ko", label: "Korean (한국어)", dotColor: "#A78BFA", meta: "KO" },
    { value: "zh", label: "Chinese (中文)", dotColor: "#A78BFA", meta: "ZH" },
    { value: "tl", label: "Tagalog / Filipino", dotColor: "#F59E0B", meta: "TL" },
    { value: "hi", label: "Hindi (हिन्दी)", dotColor: "#F59E0B", meta: "HI" },
    { value: "ar", label: "Arabic (العربية)", dotColor: "#F59E0B", meta: "AR" },
    { value: "vi", label: "Vietnamese (Tiếng Việt)", dotColor: "#F59E0B", meta: "VI" },
    { value: "ru", label: "Russian (Русский)", dotColor: "#F59E0B", meta: "RU" },
  ];

  const VOICE_NOISE_OPTIONS: HoloSelectOption[] = [
    { value: "auto", label: "Auto (AEC3 / CPU Spectral Denoiser)", dotColor: "#22D3EE", meta: "Recommended" },
    { value: "strong", label: "Strong (Loud Fans & Mechanical Keyboards)", dotColor: "#34D399", meta: "Max" },
    { value: "light", label: "Light (Quiet Studio / Headset)", dotColor: "#38BDF8", meta: "Gentle" },
    { value: "off", label: "Off (Raw 16 kHz PCM)", dotColor: "#94A3B8", meta: "Raw" },
  ];

  const VOICE_TURN_OPTIONS: HoloSelectOption[] = [
    { value: "smart", label: "Smart Adaptive (Holds Mid-Thought Pauses)", dotColor: "#22D3EE", meta: "Recommended" },
    { value: "fast", label: "Fast (~420 ms Crisp Commands)", dotColor: "#34D399", meta: "Snappy" },
    { value: "patient", label: "Patient (~1.4 s Deliberate Dictation)", dotColor: "#A78BFA", meta: "Long" },
  ];

  const handleImportCustomVoiceFile = async (file: File | null | undefined) => {
    if (!file) return;
    setCloningVoice(true);
    try {
      const dataUrl = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(String(reader.result ?? ""));
        reader.onerror = () => reject(new Error("Could not read selected audio file."));
        reader.readAsDataURL(file);
      });
      const inferredName =
        cloneVoiceName.trim() || file.name.replace(/\.[^.]+$/, "").replace(/[_-]+/g, " ").trim();
      const updated = await api.voiceImportCustomVoice({
        name: inferredName || "Custom Voice",
        audioBase64: dataUrl,
        sourceFilename: file.name,
      });
      setVoiceStatus(updated);
      setCloneVoiceName("");
      pushToast(
        `Cloned "${inferredName || "Custom Voice"}" into Pocket TTS! Click Test Voice to audition.`,
        "success"
      );
    } catch (e) {
      pushToast(`Voice clone failed: ${String(e)}`, "error");
    } finally {
      setCloningVoice(false);
    }
  };

  const VOICE_PERSONA_OPTIONS: HoloSelectOption[] = [
    { value: "butler", label: "Refined British Butler (Dry Wit · 'Sir')", dotColor: "#22D3EE", meta: "Default" },
    { value: "tactician", label: "Mission Tactician (Crisp & Composed)", dotColor: "#34D399" },
    { value: "baritone", label: "Command Intelligence (Calm & Authoritative)", dotColor: "#38BDF8" },
    { value: "concise", label: "Ultra-Concise (1-2 Brief Sentences)", dotColor: "#94A3B8" },
  ];

  const patchVoiceConfig = async (patch: Partial<VoiceConfig>) => {
    if (!voiceStatus) return;
    try {
      const updated = await api.voiceUpdateConfig({ ...voiceStatus.config, ...patch });
      setVoiceStatus(updated);
    } catch (e) {
      pushToast(`Voice config error: ${String(e)}`, "error");
    }
  };

  const patchNocaConfig = async (patch: Partial<NocaConfig>) => {
    if (!nocaStatus) return;
    try {
      const updated = await api.nocaUpdateConfig({ ...nocaStatus.config, ...patch });
      setNocaStatus(updated);
    } catch (e) {
      pushToast(`Pulse-NOCA config error: ${String(e)}`, "error");
    }
  };

  const selectedProviderMeta =
    AI_PROVIDER_CATALOG.find((p) => p.id === settings.ai_provider) ?? AI_PROVIDER_CATALOG[0];

  useEffect(() => {
    const onOpenTab = (ev: Event) => {
      const tab = (ev as CustomEvent<{ tab?: string }>).detail?.tab;
      if (tab === "general" || tab === "ai" || tab === "vault" || tab === "manual") {
        setActiveTab(tab);
      }
    };
    window.addEventListener("pulse:open-settings-tab", onOpenTab);
    return () => window.removeEventListener("pulse:open-settings-tab", onOpenTab);
  }, []);

  useEffect(() => {
    if (settingsOpen) {
      setConnResult(null);
      setNocaTestSummary(null);
      void api.listNamedSecrets().then(setSecretNames).catch(() => {});
      void api.getConfiguredAiProviders().then(setConfiguredProviders).catch(() => {});
      void api.voiceGetStatus().then(setVoiceStatus).catch(() => {});
      void api.voiceListInputDevices().then(setInputDevices).catch(() => {});
      void api.nocaGetStatus().then(setNocaStatus).catch(() => {});
    }
  }, [settingsOpen]);

  useEffect(() => {
    if (!settingsOpen) return;
    const unsubVoice = api.onEvent<VoiceStatus>("pulse://voice-state", setVoiceStatus);
    const unsubNocaStatus = api.onEvent<NocaStatus>("pulse://noca-status-changed", setNocaStatus);
    const unsubNocaAudit = api.onEvent<NocaAuditEntry>("pulse://noca-audit", (entry) => {
      setNocaStatus((prev) =>
        prev
          ? {
              ...prev,
              last_obs_id: entry.obs_id_after ?? prev.last_obs_id,
              recent_actions: [entry, ...prev.recent_actions.filter((a) => a.id !== entry.id)].slice(0, 12),
            }
          : prev
      );
    });
    return () => {
      void unsubVoice.then((fn) => fn()).catch(() => {});
      void unsubNocaStatus.then((fn) => fn()).catch(() => {});
      void unsubNocaAudit.then((fn) => fn()).catch(() => {});
    };
  }, [settingsOpen]);

  const fetchLiveModels = async (
    providerId: string,
    endpoint?: string,
    opts?: { silent?: boolean; autoSelectIfStale?: boolean }
  ) => {
    if (providerId === "local") {
      setLiveModels([]);
      return;
    }
    setLoadingLiveModels(true);
    try {
      const models = await api.listAiProviderModels(providerId, endpoint);
      setLiveModels(models);
      if (
        opts?.autoSelectIfStale &&
        models.length > 0 &&
        !models.includes(settings.ai_model)
      ) {
        void updateSettings({ ai_model: models[0] });
      }
      if (!opts?.silent) {
        pushToast(
          models.length > 0
            ? `Loaded ${models.length} live model${models.length === 1 ? "" : "s"} from ${providerId.toUpperCase()}`
            : `No chat models returned by ${providerId.toUpperCase()}`,
          models.length > 0 ? "success" : "info"
        );
      }
    } catch (e) {
      setLiveModels([]);
      if (!opts?.silent) {
        pushToast(`Could not load live models: ${String(e)}`, "error");
      }
    } finally {
      setLoadingLiveModels(false);
    }
  };

  useEffect(() => {
    if (!settingsOpen || activeTab !== "ai") return;
    const p = settings.ai_provider;
    if (p === "local") {
      setLiveModels([]);
      return;
    }
    const canFetch =
      p === "ollama" || p === "openrouter" || p === "custom" || configuredProviders.includes(p);
    if (!canFetch) {
      setLiveModels([]);
      return;
    }
    void fetchLiveModels(p, settings.ai_endpoint, { silent: true });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [settingsOpen, activeTab, settings.ai_provider, configuredProviders.join(",")]);

  const handleSaveKey = async () => {
    setSavingKey(true);
    try {
      const hadKeyText = apiKeyInput.trim().length > 0;
      await api.saveApiKey(apiKeyInput, settings.ai_provider);
      setApiKeyInput("");
      const updatedList = await api.getConfiguredAiProviders().catch(() => []);
      setConfiguredProviders(updatedList);
      await refreshAll();
      pushToast(
        hadKeyText
          ? `Saved ${selectedProviderMeta.label} API key securely in Windows Credential Manager`
          : `Cleared ${selectedProviderMeta.label} API key`,
        "success"
      );
      if (hadKeyText) {
        void fetchLiveModels(settings.ai_provider, settings.ai_endpoint, {
          silent: true,
          autoSelectIfStale: true,
        });
      } else {
        setLiveModels([]);
      }
    } catch (e) {
      pushToast(`Keychain error: ${String(e)}`, "error");
    } finally {
      setSavingKey(false);
    }
  };

  const handleTestConnection = async () => {
    setTestingConn(true);
    setConnResult(null);
    try {
      const msg = await api.testAiProviderConnection(
        settings.ai_provider,
        settings.ai_model,
        settings.ai_endpoint
      );
      setConnResult({ ok: true, msg });
      await refreshAll();
      void fetchLiveModels(settings.ai_provider, settings.ai_endpoint, { silent: true });
      pushToast(msg, "success");
    } catch (e) {
      const msg = String(e);
      setConnResult({ ok: false, msg });
      pushToast(`Connection failed: ${msg}`, "error");
    } finally {
      setTestingConn(false);
    }
  };

  const hasSelectedKey = configuredProviders.includes(settings.ai_provider);
  const displayedModelPresets =
    liveModels.length > 0 ? liveModels.slice(0, 12) : selectedProviderMeta.models;

  return (
    <AnimatePresence>
      {settingsOpen && (
        <motion.div
          key="settings-backdrop"
          variants={backdropVariants}
          initial="initial"
          animate="animate"
          exit="exit"
          className="fixed inset-0 z-50 flex items-center justify-center p-4"
          style={{ backgroundColor: "rgba(0,0,0,0.65)", backdropFilter: "blur(10px)" }}
          onClick={() => setSettingsOpen(false)}
        >
          <motion.div
            key="settings-dialog"
            variants={modalVariants}
            initial="initial"
            animate="animate"
            exit="exit"
            className="w-full max-w-3xl max-h-[88vh] rounded-2xl border flex flex-col overflow-hidden"
            style={{
              backgroundColor: "var(--bg-elevated)",
              borderColor: "var(--border-strong)",
              boxShadow: "var(--shadow-elevated)",
            }}
            onClick={(e) => e.stopPropagation()}
          >
            {/* Header + Segmented Tabs */}
            <div
              className="px-5 pt-4 pb-3 border-b space-y-3 shrink-0"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2">
                  <Sliders className="w-4 h-4" style={{ color: "var(--accent)" }} />
                  <h2 className="text-sm font-semibold">Pulse Settings &amp; Command Center</h2>
                </div>
                <button
                  type="button"
                  onClick={() => setSettingsOpen(false)}
                  className="opacity-60 hover:opacity-100 cursor-pointer p-1"
                  aria-label="Close settings"
                >
                  <X className="w-4 h-4" />
                </button>
              </div>

              <div
                className="flex items-center p-1 rounded-xl border gap-1 overflow-x-auto"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
              >
                {(
                  [
                    { id: "general", label: "General & Look", icon: <Palette className="w-3.5 h-3.5" /> },
                    { id: "ai", label: "AI & Cloud APIs", icon: <Cloud className="w-3.5 h-3.5" /> },
                    { id: "vault", label: "Vault & Backups", icon: <Archive className="w-3.5 h-3.5" /> },
                    { id: "manual", label: "App Manual", icon: <BookOpen className="w-3.5 h-3.5" /> },
                  ] as const
                ).map((t) => {
                  const active = activeTab === t.id;
                  return (
                    <button
                      key={t.id}
                      type="button"
                      onClick={() => setActiveTab(t.id)}
                      className="relative flex-1 flex items-center justify-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium cursor-pointer transition-colors whitespace-nowrap"
                      style={{
                        color: active ? "var(--accent-hover)" : "var(--text-secondary)",
                      }}
                    >
                      {active && (
                        <motion.span
                          layoutId="settings-tab-pill"
                          transition={springs.pill}
                          className="absolute inset-0 rounded-lg"
                          style={{ backgroundColor: "var(--accent-soft)" }}
                        />
                      )}
                      <span className="relative z-10 flex items-center gap-1.5">
                        {t.icon}
                        {t.label}
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>

            {/* Tab Content */}
            <div className="flex-1 overflow-y-auto p-5 text-xs">
              {activeTab === "general" && (
                <div className="space-y-6">
                  {/* Appearance & Motion */}
                  <section className="space-y-3">
                    <h3
                      className="font-semibold uppercase tracking-wider text-[10.5px] flex items-center gap-1.5"
                      style={{ color: "var(--text-muted)" }}
                    >
                      <Palette className="w-3.5 h-3.5" /> Appearance, Accent &amp; Motion
                    </h3>
                    <div className="grid grid-cols-2 gap-2.5">
                      {(["dark", "light"] as ThemeMode[]).map((mode) => (
                        <button
                          key={mode}
                          type="button"
                          onClick={() => void updateSettings({ theme: mode })}
                          className="p-3 rounded-xl border text-left transition-colors cursor-pointer"
                          style={{
                            backgroundColor:
                              settings.theme === mode ? "var(--accent-soft)" : "var(--bg-surface)",
                            borderColor:
                              settings.theme === mode ? "var(--accent)" : "var(--border-subtle)",
                          }}
                        >
                          <div className="font-semibold">
                            {mode === "dark" ? "Obsidian Dark" : "Studio Light"}
                          </div>
                          <div className="text-[11px] mt-0.5" style={{ color: "var(--text-muted)" }}>
                            {mode === "dark"
                              ? "Deep obsidian surfaces & crisp contrast"
                              : "Clean studio daylight contrast"}
                          </div>
                        </button>
                      ))}
                    </div>

                    <div className="flex flex-wrap gap-2">
                      {ACCENTS.map((a) => (
                        <button
                          key={a.id}
                          type="button"
                          onClick={() => void updateSettings({ accent: a.id })}
                          className="flex items-center gap-2 px-3 py-1.5 rounded-xl border cursor-pointer"
                          style={{
                            backgroundColor:
                              settings.accent === a.id ? `${a.color}22` : "var(--bg-surface)",
                            borderColor: settings.accent === a.id ? a.color : "var(--border-subtle)",
                          }}
                        >
                          <span className="w-3 h-3 rounded-full" style={{ backgroundColor: a.color }} />
                          <span>{a.label}</span>
                          {settings.accent === a.id && <Check className="w-3 h-3" style={{ color: a.color }} />}
                        </button>
                      ))}
                    </div>

                    <div className="space-y-1.5 pt-1">
                      <span className="flex items-center gap-1.5 font-medium" style={{ color: "var(--text-secondary)" }}>
                        <Sparkles className="w-3.5 h-3.5 text-cyan-400" /> Motion Profile
                      </span>
                      <div className="grid grid-cols-3 gap-2">
                        {(
                          [
                            { id: "hyper", label: "Cinematic FX", desc: "GPU View Transitions, BorderBeams, Spotlights & Sparks" },
                            { id: "snappy", label: "Sleek Snappy", desc: "Clean GPU depth dissolve & cursor spotlights" },
                            { id: "reduced", label: "Reduced", desc: "Instant transitions & zero animation FX" },
                          ] as const
                        ).map((m) => (
                          <motion.button
                            key={m.id}
                            type="button"
                            whileTap={{ scale: 0.98 }}
                            transition={springs.snappy}
                            onClick={() => void updateSettings({ motion_intensity: m.id })}
                            className="p-2.5 rounded-xl border text-left cursor-pointer transition-colors"
                            style={{
                              backgroundColor:
                                settings.motion_intensity === m.id ? "var(--accent-soft)" : "var(--bg-surface)",
                              borderColor:
                                settings.motion_intensity === m.id ? "var(--accent)" : "var(--border-subtle)",
                            }}
                          >
                            <div className="font-semibold">{m.label}</div>
                            <div className="text-[10px] mt-0.5 opacity-70">{m.desc}</div>
                          </motion.button>
                        ))}
                      </div>
                    </div>

                    <div className="space-y-1.5 pt-2">
                      <span className="flex items-center gap-1.5 font-medium" style={{ color: "var(--text-secondary)" }}>
                        <Zap className="w-3.5 h-3.5 text-emerald-400" /> Hardware Performance Engine
                      </span>
                      <div className="grid grid-cols-3 gap-2">
                        {(
                          [
                            {
                              id: "full_potential",
                              label: "Full Potential",
                              desc: "Max CPU batch threads, 2048/512 GPU prefill & up to 128 MB SQLite RAM cache",
                            },
                            {
                              id: "balanced",
                              label: "Balanced",
                              desc: "Smooth daily speed with moderate RAM cache & concurrency",
                            },
                            {
                              id: "eco",
                              label: "Eco / Quiet",
                              desc: "Lower background concurrency & battery-friendly priority",
                            },
                          ] as const
                        ).map((pm) => (
                          <motion.button
                            key={pm.id}
                            type="button"
                            whileTap={{ scale: 0.98 }}
                            transition={springs.snappy}
                            onClick={() => void updateSettings({ performance_mode: pm.id })}
                            className="p-2.5 rounded-xl border text-left cursor-pointer transition-colors"
                            style={{
                              backgroundColor:
                                (settings.performance_mode ?? "full_potential") === pm.id
                                  ? "var(--accent-soft)"
                                  : "var(--bg-surface)",
                              borderColor:
                                (settings.performance_mode ?? "full_potential") === pm.id
                                  ? "var(--accent)"
                                  : "var(--border-subtle)",
                            }}
                          >
                            <div className="font-semibold">{pm.label}</div>
                            <div className="text-[10px] mt-0.5 opacity-70">{pm.desc}</div>
                          </motion.button>
                        ))}
                      </div>
                    </div>
                  </section>

                  {/* Deep Work, Tray & Reminders */}
                  <section className="space-y-3 pt-4 border-t" style={{ borderColor: "var(--border-subtle)" }}>
                    <h3
                      className="font-semibold uppercase tracking-wider text-[10.5px] flex items-center gap-1.5"
                      style={{ color: "var(--text-muted)" }}
                    >
                      <Shield className="w-3.5 h-3.5" /> Deep Work, System Tray &amp; Reminders
                    </h3>

                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                      <label className="space-y-1">
                        <span style={{ color: "var(--text-muted)" }}>Global Floating Capture Hotkey</span>
                        <input
                          value={settings.global_hotkey}
                          onChange={(e) => void updateSettings({ global_hotkey: e.target.value })}
                          className="w-full rounded-xl border px-3 py-2 font-mono outline-none"
                          style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                        />
                      </label>

                      <label className="space-y-1">
                        <span style={{ color: "var(--text-muted)" }}>Built-in Local MCP &amp; Media Port</span>
                        <input
                          type="number"
                          value={settings.mcp_server_port}
                          onChange={(e) =>
                            void updateSettings({ mcp_server_port: Number(e.target.value) || 41937 })
                          }
                          className="w-full rounded-xl border px-3 py-2 font-mono outline-none"
                          style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                        />
                      </label>
                    </div>

                    <div className="space-y-2">
                      {[
                        {
                          key: "minimize_to_tray" as const,
                          title: "Minimize to System Tray on Close (Near-Zero RAM)",
                          desc: "Hides main window to tray & hibernates all active social WebViews automatically.",
                          val: settings.minimize_to_tray,
                        },
                        {
                          key: "reminder_notifications" as const,
                          title: "Native Windows Scheduled Block Reminders",
                          desc: "Fires native OS notifications when scheduled time-blocks begin.",
                          val: settings.reminder_notifications,
                        },
                        {
                          key: "focus_shield_auto" as const,
                          title: "Auto-engage Focus Shield during Pomodoro",
                          desc: "Automatically lock & mute all social WebViews whenever you start a focus timer.",
                          val: settings.focus_shield_auto,
                        },
                        {
                          key: "focus_sound_enabled" as const,
                          title: "Tactile Audio Feedback",
                          desc: "Subtle completion chimes, streak cues, and Pomodoro bell.",
                          val: settings.focus_sound_enabled,
                        },
                      ].map((row) => (
                        <label
                          key={row.key}
                          className="flex items-center justify-between p-3 rounded-xl border cursor-pointer"
                          style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                        >
                          <div>
                            <div className="font-medium">{row.title}</div>
                            <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                              {row.desc}
                            </div>
                          </div>
                          <input
                            type="checkbox"
                            checked={row.val}
                            onChange={(e) => void updateSettings({ [row.key]: e.target.checked })}
                            className="w-4 h-4 accent-indigo-500"
                          />
                        </label>
                      ))}
                    </div>
                  </section>

                  {/* Signed Auto-Updater & Version */}
                  <section className="space-y-3 pt-4 border-t" style={{ borderColor: "var(--border-subtle)" }}>
                    <h3
                      className="font-semibold uppercase tracking-wider text-[10.5px] flex items-center gap-1.5"
                      style={{ color: "var(--text-muted)" }}
                    >
                      <ShieldCheck className="w-3.5 h-3.5 text-emerald-400" /> Signed Auto-Updates &amp; Version
                    </h3>
                    <div
                      className="rounded-xl border p-3.5 flex flex-wrap items-center justify-between gap-3"
                      style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                    >
                      <div className="space-y-1 min-w-0">
                        <div className="flex items-center gap-2 flex-wrap">
                          <span className="font-semibold text-[12.5px]">Pulse v{appVersion}</span>
                          <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono bg-emerald-500/15 text-emerald-300 border border-emerald-500/30">
                            <ShieldCheck className="w-3 h-3" />
                            Ed25519 Verified
                          </span>
                          {updateInfo?.available && updateInfo.version && (
                            <span className="px-2 py-0.5 rounded-full text-[10px] font-mono bg-cyan-500/15 text-cyan-300 border border-cyan-500/30">
                              v{updateInfo.version} ready
                            </span>
                          )}
                        </div>
                        <p className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                          {updateInfo?.message ||
                            "Checks DRWN-DEV/pulse GitHub Releases automatically on launch and verifies every update cryptographically."}
                        </p>
                      </div>

                      <div className="flex items-center gap-2 shrink-0">
                        <button
                          type="button"
                          disabled={updateChecking || updateInstalling}
                          onClick={() => void checkForUpdates({ silent: false, openModalIfAvailable: true })}
                          className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl border text-xs font-medium cursor-pointer disabled:opacity-50 hover:bg-white/5 transition-colors"
                          style={{
                            backgroundColor: "var(--bg-canvas)",
                            borderColor: "var(--border-subtle)",
                            color: "var(--text-primary)",
                          }}
                        >
                          <RefreshCw className={`w-3.5 h-3.5 ${updateChecking ? "animate-spin" : ""}`} />
                          {updateChecking ? "Checking..." : "Check for Updates"}
                        </button>

                        {updateInfo?.available && (
                          <button
                            type="button"
                            onClick={() => {
                              setSettingsOpen(false);
                              setUpdateModalOpen(true);
                            }}
                            className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-xs font-semibold text-white cursor-pointer hover:brightness-110 transition-all"
                            style={{ background: "linear-gradient(135deg, #10B981, #06B6D4)" }}
                          >
                            <Download className="w-3.5 h-3.5" />
                            Update v{updateInfo.version}
                          </button>
                        )}
                      </div>
                    </div>
                  </section>
                </div>
              )}

              {activeTab === "ai" && (
                <div className="space-y-5">
                  <div
                    className="rounded-2xl border p-3.5 flex items-center justify-between gap-3"
                    style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--accent-border)" }}
                  >
                    <div className="space-y-0.5">
                      <div className="font-semibold flex items-center gap-1.5 text-[12.5px]">
                        <Cpu className="w-4 h-4" style={{ color: "var(--accent)" }} />
                        Unrestricted Full-App AI Authority
                      </div>
                      <p className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                        Every provider below gets full access to all 60 Pulse workflow tools (Tasks, Bulk Ops, Calendar, Storyboards, Multi-Account Socials, Captions, Automations, Pulse-NOCA UI Control) + connected MCP servers. Each provider keeps its own key in Windows Credential Manager.
                      </p>
                    </div>
                  </div>

                  {/* Provider Grid */}
                  <div className="grid grid-cols-1 sm:grid-cols-3 gap-2">
                    {AI_PROVIDER_CATALOG.map((p) => {
                      const active = settings.ai_provider === p.id;
                      const keySaved = configuredProviders.includes(p.id);
                      return (
                        <button
                          key={p.id}
                          type="button"
                          onClick={() => {
                            setConnResult(null);
                            void updateSettings({
                              ai_provider: p.id,
                              ai_model: p.models[0],
                              ai_endpoint: p.defaultEndpoint ?? settings.ai_endpoint,
                            });
                          }}
                          className="p-2.5 rounded-xl border text-left cursor-pointer transition-all hover:brightness-110"
                          style={{
                            backgroundColor: active ? "var(--accent-soft)" : "var(--bg-surface)",
                            borderColor: active ? "var(--accent)" : "var(--border-subtle)",
                          }}
                        >
                          <div className="flex items-center justify-between gap-1">
                            <span className="font-semibold text-[12px] truncate">{p.label}</span>
                            {p.needsKey ? (
                              <span
                                className="text-[9px] font-mono px-1.5 py-0.5 rounded-full shrink-0"
                                style={{
                                  backgroundColor: keySaved
                                    ? "rgba(16,185,129,0.18)"
                                    : "var(--bg-canvas)",
                                  color: keySaved ? "#34D399" : "var(--text-muted)",
                                }}
                              >
                                {keySaved ? "KEY OK" : "API KEY"}
                              </span>
                            ) : (
                              <span className="text-[9px] font-mono px-1.5 py-0.5 rounded-full bg-cyan-500/15 text-cyan-300 shrink-0">
                                LOCAL
                              </span>
                            )}
                          </div>
                          <div className="text-[10.5px] mt-1 opacity-70 line-clamp-1">
                            {p.tagline}
                          </div>
                        </button>
                      );
                    })}
                  </div>

                  {/* Active Provider Configuration */}
                  <div
                    className="rounded-2xl border p-4 space-y-3.5"
                    style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="font-semibold text-[12.5px]">
                        Configure {selectedProviderMeta.label}
                      </span>
                      {settings.ai_provider !== "local" && (
                        <button
                          type="button"
                          disabled={testingConn}
                          onClick={() => void handleTestConnection()}
                          className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl border text-[11px] font-medium cursor-pointer hover:bg-white/10 disabled:opacity-50"
                          style={{ borderColor: "var(--border-strong)", color: "#34D399" }}
                        >
                          <PlugZap className="w-3.5 h-3.5" />
                          {testingConn ? "Testing..." : "Test Connection"}
                        </button>
                      )}
                    </div>

                    {/* Live / Curated Model Presets */}
                    <div className="space-y-1.5">
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex items-center gap-2">
                          <span style={{ color: "var(--text-muted)" }}>
                            Model ID (click a model or type any ID)
                          </span>
                          {liveModels.length > 0 && (
                            <span className="px-1.5 py-0.5 rounded-md font-mono text-[9.5px] bg-emerald-500/15 text-emerald-300 border border-emerald-500/30">
                              LIVE FROM API · {liveModels.length}
                            </span>
                          )}
                        </div>
                        {settings.ai_provider !== "local" && (
                          <button
                            type="button"
                            disabled={loadingLiveModels}
                            onClick={() =>
                              void fetchLiveModels(settings.ai_provider, settings.ai_endpoint, {
                                silent: false,
                              })
                            }
                            className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[10.5px] font-medium cursor-pointer hover:bg-white/10 disabled:opacity-50"
                            style={{ borderColor: "var(--border-subtle)", color: "#67E8F9" }}
                            title="Query this provider's live /models endpoint with your saved API key"
                          >
                            <RefreshCw
                              className={`w-3 h-3 ${loadingLiveModels ? "animate-spin" : ""}`}
                            />
                            {loadingLiveModels ? "Fetching..." : "Fetch Live Models"}
                          </button>
                        )}
                      </div>
                      <div className="flex flex-wrap gap-1.5 max-h-[96px] overflow-y-auto pr-1">
                        {displayedModelPresets.map((m) => (
                          <button
                            key={m}
                            type="button"
                            onClick={() => void updateSettings({ ai_model: m })}
                            className="px-2.5 py-1 rounded-lg border font-mono text-[10.5px] cursor-pointer transition-colors"
                            style={{
                              backgroundColor:
                                settings.ai_model === m ? "var(--accent-soft)" : "var(--bg-canvas)",
                              borderColor:
                                settings.ai_model === m ? "var(--accent-border)" : "var(--border-subtle)",
                              color:
                                settings.ai_model === m ? "var(--accent-hover)" : "var(--text-secondary)",
                            }}
                          >
                            {m}
                          </button>
                        ))}
                      </div>
                      <input
                        value={settings.ai_model}
                        onChange={(e) => void updateSettings({ ai_model: e.target.value })}
                        placeholder="Custom model identifier..."
                        className="w-full rounded-xl border px-3 py-2 font-mono outline-none"
                        style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                      />
                    </div>

                    {/* Optional Endpoint URL (Ollama / Custom) */}
                    {selectedProviderMeta.needsEndpoint && (
                      <label className="block space-y-1">
                        <span style={{ color: "var(--text-muted)" }}>Endpoint URL (OpenAI-compatible `/v1/chat/completions`)</span>
                        <input
                          value={settings.ai_endpoint}
                          onChange={(e) => void updateSettings({ ai_endpoint: e.target.value })}
                          placeholder={selectedProviderMeta.defaultEndpoint}
                          className="w-full rounded-xl border px-3 py-2 font-mono outline-none"
                          style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                        />
                      </label>
                    )}

                    {/* Per-Provider API Key */}
                    {settings.ai_provider !== "local" && settings.ai_provider !== "ollama" && (
                      <div className="space-y-1.5">
                        <span style={{ color: "var(--text-muted)" }}>
                          {selectedProviderMeta.label} API Key (encrypted in Windows Credential Manager)
                        </span>
                        <div className="flex items-center gap-2">
                          <input
                            type="password"
                            value={apiKeyInput}
                            onChange={(e) => setApiKeyInput(e.target.value)}
                            placeholder={
                              hasSelectedKey
                                ? `● ${selectedProviderMeta.label} key saved (paste new to replace, or leave blank & Save to clear)`
                                : `Paste your ${selectedProviderMeta.label} API key...`
                            }
                            className="flex-1 rounded-xl border px-3 py-2 font-mono outline-none"
                            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                          />
                          <button
                            type="button"
                            disabled={savingKey}
                            onClick={() => void handleSaveKey()}
                            className="px-4 py-2 rounded-xl font-semibold text-white cursor-pointer"
                            style={{ backgroundColor: "var(--accent)" }}
                          >
                            {savingKey ? "Saving..." : "Save Key"}
                          </button>
                        </div>
                      </div>
                    )}

                    {connResult && (
                      <div
                        className="rounded-xl border px-3 py-2 font-mono text-[11px]"
                        style={{
                          backgroundColor: connResult.ok
                            ? "rgba(16,185,129,0.12)"
                            : "rgba(244,63,94,0.12)",
                          borderColor: connResult.ok
                            ? "rgba(16,185,129,0.4)"
                            : "rgba(244,63,94,0.4)",
                          color: connResult.ok ? "#34D399" : "#FB7185",
                        }}
                      >
                        {connResult.msg}
                      </div>
                    )}
                  </div>

                  {/* Universal Local Engine & Hardware Runtime (Scales Across Any GPU / Multi-VRAM / CPU Rig) */}
                  {localLlmStatus?.config && (
                    <div
                      className="rounded-2xl border p-4 space-y-3.5"
                      style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                    >
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div>
                          <div className="font-semibold text-[12.5px] flex items-center gap-1.5">
                            <Cpu className="w-3.5 h-3.5 text-cyan-400" />
                            Local Engine &amp; Hardware Runtime
                          </div>
                          <div className="text-[10.5px] mt-0.5" style={{ color: "var(--text-muted)" }}>
                            Detected: <span className="font-mono">{localLlmStatus.hardware.gpu_name}</span>
                            {localLlmStatus.hardware.vram_total_mb > 0
                              ? ` · ${(localLlmStatus.hardware.vram_total_mb / 1024).toFixed(1)} GB VRAM`
                              : " · System RAM / CPU"}
                            {` · ${localLlmStatus.hardware.cpu_threads} threads`}
                          </div>
                        </div>
                        {localLlmStatus.state === "ready" && (
                          <button
                            type="button"
                            disabled={reloadingEngine}
                            onClick={async () => {
                              setReloadingEngine(true);
                              try {
                                await api.restartLocalLlmModel();
                                await refreshLocalLlm();
                                pushToast("Reloaded local model with updated runtime settings", "success");
                              } catch (e) {
                                pushToast(String(e), "error");
                              } finally {
                                setReloadingEngine(false);
                              }
                            }}
                            className="px-3 py-1.5 rounded-xl text-[11px] font-semibold text-white cursor-pointer disabled:opacity-50"
                            style={{ backgroundColor: "var(--accent)" }}
                          >
                            {reloadingEngine ? "Reloading..." : "Apply & Reload Model"}
                          </button>
                        )}
                      </div>

                      {/* Universal Backend Picker */}
                      <div className="grid grid-cols-2 sm:grid-cols-3 gap-2">
                        {(
                          [
                            { id: "cuda13", label: "NVIDIA CUDA 13.5", desc: "RTX 50-series & latest CUDA" },
                            { id: "cuda12", label: "NVIDIA CUDA 12.4", desc: "RTX 20 / 30 / 40 series" },
                            { id: "prism-cuda13", label: "PrismML CUDA (Ternary)", desc: "Auto for PTQ1_0 / Bonsai 27B" },
                            { id: "vulkan", label: "Vulkan GPU (Universal)", desc: "NVIDIA, AMD Radeon & Intel" },
                            { id: "cpu", label: "CPU Engine (AVX2)", desc: "Works on any PC without dGPU" },
                          ] as const
                        ).map((b) => {
                          const installed = localLlmStatus.installed_backends.includes(b.id);
                          const selected = localLlmStatus.config.backend === b.id;
                          return (
                            <div
                              key={b.id}
                              className="rounded-xl border p-2.5 space-y-1.5"
                              style={{
                                backgroundColor: selected ? "var(--accent-soft)" : "var(--bg-canvas)",
                                borderColor: selected ? "var(--accent-border)" : "var(--border-subtle)",
                              }}
                            >
                              <div className="flex items-center justify-between gap-1 font-semibold text-[11px]">
                                <span className="truncate">{b.label}</span>
                                {installed && <Check className="w-3 h-3 text-emerald-400 shrink-0" />}
                              </div>
                              <div className="text-[10px] opacity-65">{b.desc}</div>
                              {installed ? (
                                <button
                                  type="button"
                                  onClick={() =>
                                    void api
                                      .updateLocalLlmConfig({ backend: b.id })
                                      .then(refreshLocalLlm)
                                  }
                                  className="px-2 py-0.5 rounded-lg border text-[10.5px] cursor-pointer"
                                  style={{ borderColor: "var(--border-strong)" }}
                                >
                                  {selected ? "Active" : "Select"}
                                </button>
                              ) : (
                                <button
                                  type="button"
                                  disabled={installingEngine !== null}
                                  onClick={async () => {
                                    setInstallingEngine(b.id);
                                    try {
                                      await api.installLocalLlmEngine(b.id);
                                      await refreshLocalLlm();
                                      pushToast(`Installed ${b.label}`, "success");
                                    } catch (e) {
                                      pushToast(String(e), "error");
                                    } finally {
                                      setInstallingEngine(null);
                                    }
                                  }}
                                  className="px-2 py-0.5 rounded-lg text-[10.5px] font-semibold text-white cursor-pointer disabled:opacity-50"
                                  style={{ backgroundColor: "var(--accent)" }}
                                >
                                  {installingEngine === b.id ? "Installing..." : "Install"}
                                </button>
                              )}
                            </div>
                          );
                        })}
                      </div>

                      {/* Universal Scaling Controls (4GB Laptop -> 48GB+ Workstation) */}
                      <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
                        <label className="space-y-1">
                          <span style={{ color: "var(--text-muted)" }}>Context Window</span>
                          <select
                            value={localLlmStatus.config.ctx_size}
                            onChange={(e) =>
                              void api
                                .updateLocalLlmConfig({ ctx_size: Number(e.target.value) })
                                .then(refreshLocalLlm)
                            }
                            className="w-full rounded-xl border px-2.5 py-1.5 font-mono text-[11px] outline-none"
                            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                          >
                            <option value={4096}>4,096 (Compact)</option>
                            <option value={8192}>8,192 (Balanced)</option>
                            <option value={16384}>16,384 (Long Context · Recommended)</option>
                            <option value={32768}>32,768 (Extended · Hybrid DeltaNet 8GB+)</option>
                            <option value={65536}>65,536 (Deep Memory · 12GB+ / Hybrid)</option>
                            <option value={131072}>131,072 (Max Context · 24GB+)</option>
                          </select>
                        </label>

                        <label className="space-y-1">
                          <span style={{ color: "var(--text-muted)" }}>KV Cache Quant</span>
                          <select
                            value={localLlmStatus.config.kv_cache_quant}
                            onChange={(e) =>
                              void api
                                .updateLocalLlmConfig({ kv_cache_quant: e.target.value })
                                .then(refreshLocalLlm)
                            }
                            className="w-full rounded-xl border px-2.5 py-1.5 font-mono text-[11px] outline-none"
                            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                          >
                            <option value="q8_0">Q8_0 (Balanced · 50% Less VRAM)</option>
                            <option value="q4_0">Q4_0 (Ultra-Lean · 75% Less VRAM)</option>
                            <option value="f16">FP16 (Uncompressed · High VRAM)</option>
                          </select>
                        </label>

                        <label className="space-y-1">
                          <span style={{ color: "var(--text-muted)" }}>GPU Offload (-ngl)</span>
                          <select
                            value={localLlmStatus.config.gpu_layers}
                            onChange={(e) =>
                              void api
                                .updateLocalLlmConfig({ gpu_layers: Number(e.target.value) })
                                .then(refreshLocalLlm)
                            }
                            className="w-full rounded-xl border px-2.5 py-1.5 font-mono text-[11px] outline-none"
                            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                          >
                            <option value={-1}>Smart Auto (Adapts to Hardware)</option>
                            <option value={99}>All Layers on GPU (99)</option>
                            <option value={0}>CPU Only (0)</option>
                          </select>
                        </label>

                        <label className="space-y-1">
                          <span style={{ color: "var(--text-muted)" }}>CPU Threads ({localLlmStatus.config.threads})</span>
                          <input
                            type="number"
                            min={2}
                            max={64}
                            value={localLlmStatus.config.threads}
                            onChange={(e) =>
                              void api
                                .updateLocalLlmConfig({ threads: Number(e.target.value) || 8 })
                                .then(refreshLocalLlm)
                            }
                            className="w-full rounded-xl border px-2.5 py-1.5 font-mono text-[11px] outline-none"
                            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                          />
                        </label>

                        <label className="space-y-1">
                          <span style={{ color: "var(--text-muted)" }}>Max Output Tokens</span>
                          <input
                            type="number"
                            min={256}
                            max={16384}
                            step={256}
                            value={localLlmStatus.config.max_tokens}
                            onChange={(e) =>
                              void api
                                .updateLocalLlmConfig({ max_tokens: Number(e.target.value) || 2048 })
                                .then(refreshLocalLlm)
                            }
                            className="w-full rounded-xl border px-2.5 py-1.5 font-mono text-[11px] outline-none"
                            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                          />
                        </label>

                        <label className="space-y-1">
                          <span style={{ color: "var(--text-muted)" }}>
                            Temperature ({localLlmStatus.config.temperature.toFixed(2)})
                          </span>
                          <input
                            type="range"
                            min={0}
                            max={1.2}
                            step={0.05}
                            value={localLlmStatus.config.temperature}
                            onChange={(e) =>
                              void api
                                .updateLocalLlmConfig({ temperature: Number(e.target.value) })
                                .then(refreshLocalLlm)
                            }
                            className="w-full accent-indigo-500 mt-1.5"
                          />
                        </label>
                      </div>

                      <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                        <label
                          className="flex items-center justify-between p-2.5 rounded-xl border cursor-pointer"
                          style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                        >
                          <div>
                            <div className="font-medium text-[11px]">Flash Attention 2</div>
                            <div className="text-[10px] opacity-65">Faster &amp; lower VRAM on modern GPUs</div>
                          </div>
                          <input
                            type="checkbox"
                            checked={localLlmStatus.config.flash_attn}
                            onChange={(e) =>
                              void api
                                .updateLocalLlmConfig({ flash_attn: e.target.checked })
                                .then(refreshLocalLlm)
                            }
                            className="w-4 h-4 accent-indigo-500"
                          />
                        </label>
                        <label
                          className="flex items-center justify-between p-2.5 rounded-xl border cursor-pointer"
                          style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                        >
                          <div>
                            <div className="font-medium text-[11px]">Live Pulse World Map Injection</div>
                            <div className="text-[10px] opacity-65">Keep AI aware of live tasks, boards &amp; drafts</div>
                          </div>
                          <input
                            type="checkbox"
                            checked={localLlmStatus.config.inject_live_tasks}
                            onChange={(e) =>
                              void api
                                .updateLocalLlmConfig({ inject_live_tasks: e.target.checked })
                                .then(refreshLocalLlm)
                            }
                            className="w-4 h-4 accent-indigo-500"
                          />
                        </label>
                      </div>
                    </div>
                  )}

                  {/* DARWIN Live Voice Link & British Butler Persona (100% CPU-Only, 0 MB GPU VRAM) */}
                  {voiceStatus && (
                    <div
                      className="rounded-2xl border p-4 space-y-3.5"
                      style={{
                        backgroundColor: "var(--bg-surface)",
                        borderColor: "rgba(34, 211, 238, 0.24)",
                      }}
                    >
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div>
                          <div className="font-semibold text-[12.5px] flex items-center gap-1.5">
                            <Mic className="w-3.5 h-3.5 text-cyan-400" />
                            DARWIN Live Voice Link &amp; Persona
                            <span className="px-1.5 py-0.5 rounded-full font-mono text-[9px] bg-emerald-500/15 text-emerald-300 border border-emerald-500/30">
                              0 MB GPU VRAM · CPU-ONLY
                            </span>
                          </div>
                          <div className="text-[10.5px] mt-0.5" style={{ color: "var(--text-muted)" }}>
                            Pure-Rust Kyutai Pocket TTS (Expressive Affective Prosody + Baritone Mastering + Voice Cloning) paired with NVIDIA Parakeet-TDT 0.6B Speech Recognition (6% WER, Studio Mic AGC/HPF &amp; &ldquo;Hey Darwin&rdquo; wake word). Preserves 100% GPU LLM speed.
                          </div>
                        </div>
                        <div className="flex items-center gap-2">
                          {voiceStatus.pack_installed &&
                          activeSttInstalled &&
                          (!isPocketEngine || voiceStatus.pocket_installed) ? (
                            <button
                              type="button"
                              disabled={previewingVoice}
                              onClick={async () => {
                                setPreviewingVoice(true);
                                try {
                                  await api.voicePreview(
                                    voiceStatus.config.voice_id,
                                    voiceStatus.config.speed
                                  );
                                } catch (e) {
                                  pushToast(String(e), "error");
                                } finally {
                                  setPreviewingVoice(false);
                                }
                              }}
                              className="px-3 py-1.5 rounded-xl border text-[11px] font-semibold text-cyan-300 hover:bg-cyan-500/15 flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
                              style={{ borderColor: "rgba(34,211,238,0.4)" }}
                            >
                              <Volume2 className="w-3.5 h-3.5" />
                              {previewingVoice ? "Speaking..." : "Test Voice"}
                            </button>
                          ) : (
                            <button
                              type="button"
                              disabled={installingVoice || voiceStatus.downloading}
                              onClick={async () => {
                                setInstallingVoice(true);
                                try {
                                  const st = await api.voiceInstallPack();
                                  setVoiceStatus(st);
                                  pushToast("DARWIN Universal Voice Pack installed & ready!", "success");
                                } catch (e) {
                                  pushToast(`Voice Pack install failed: ${String(e)}`, "error");
                                } finally {
                                  setInstallingVoice(false);
                                }
                              }}
                              className="px-3 py-1.5 rounded-xl text-[11px] font-semibold text-slate-950 bg-cyan-400 hover:brightness-110 flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
                            >
                              <Download className="w-3.5 h-3.5" />
                              {voiceStatus.downloading
                                ? `${Math.round(voiceStatus.download_percent)}%`
                                : voiceStatus.pack_installed && !voiceStatus.pocket_installed
                                  ? "Install Pocket TTS (~230 MB)"
                                  : "Install Recommended Voice Pack"}
                            </button>
                          )}
                        </div>
                      </div>

                      {/* Pure-Rust TTS + In-Process ASR Engine Switchers */}
                      <div className="grid grid-cols-1 gap-2">
                        <div className="flex flex-wrap items-center justify-between gap-2 p-2 rounded-xl border" style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}>
                          <div className="flex items-center gap-1.5 text-[11px] font-medium">
                            <Sparkles className="w-3.5 h-3.5 text-cyan-400" />
                            <span>Neural Voice Engine (TTS)</span>
                          </div>
                          <div className="flex items-center gap-1 p-0.5 rounded-lg border" style={{ borderColor: "var(--border-subtle)" }}>
                            <button
                              type="button"
                              onClick={() =>
                                void patchVoiceConfig({
                                  tts_engine: "pocket",
                                  voice_id: voiceStatus.config.voice_id.startsWith("custom:")
                                    ? voiceStatus.config.voice_id
                                    : voiceStatus.config.voice_id.startsWith("jarvis_") ||
                                        voiceStatus.config.voice_id.startsWith("pocket_")
                                      ? voiceStatus.config.voice_id
                                      : voiceStatus.jarvis_installed
                                        ? "jarvis_authentic"
                                        : "pocket_butler",
                                })
                              }
                              className={`px-2.5 py-1 rounded-md text-[10.5px] font-semibold transition cursor-pointer ${
                                isPocketEngine
                                  ? "bg-cyan-400/20 text-cyan-200 border border-cyan-400/40"
                                  : "text-slate-400 hover:text-slate-200"
                              }`}
                            >
                              Kyutai Pocket TTS · Rust (~60ms)
                            </button>
                            <button
                              type="button"
                              onClick={() =>
                                void patchVoiceConfig({
                                  tts_engine: "kokoro",
                                  voice_id: voiceStatus.config.voice_id.startsWith("b")
                                    ? voiceStatus.config.voice_id
                                    : "bm_george",
                                })
                              }
                              className={`px-2.5 py-1 rounded-md text-[10.5px] font-semibold transition cursor-pointer ${
                                !isPocketEngine
                                  ? "bg-indigo-400/20 text-indigo-200 border border-indigo-400/40"
                                  : "text-slate-400 hover:text-slate-200"
                              }`}
                            >
                              Kokoro-82M · ONNX
                            </button>
                          </div>
                        </div>

                        {/* Hardware- & Language-Adaptive Tiered Local Speech Recognition (0 MB VRAM) */}
                        <div
                          className="p-2.5 rounded-xl border space-y-2.5"
                          style={{
                            backgroundColor: "var(--bg-canvas)",
                            borderColor: "var(--border-subtle)",
                          }}
                        >
                          <div className="flex flex-wrap items-center justify-between gap-2">
                            <div className="flex items-center gap-1.5 text-[11px] font-medium">
                              <Mic className="w-3.5 h-3.5 text-emerald-400" />
                              <span>Universal Local Speech Recognition (STT · CPU-Only)</span>
                            </div>
                            <button
                              type="button"
                              onClick={() => void patchVoiceConfig({ stt_engine: "auto" })}
                              className={`px-2 py-0.5 rounded-md text-[10px] font-semibold transition cursor-pointer ${
                                selectedSttTier === "auto"
                                  ? "bg-cyan-400/20 text-cyan-200 border border-cyan-400/40"
                                  : "text-slate-400 hover:text-slate-200 border border-transparent"
                              }`}
                            >
                              Auto ({activeSttTier.toUpperCase()})
                            </button>
                          </div>

                          {voiceStatus.recommended_reason && (
                            <div
                              className="text-[10px] px-2.5 py-1.5 rounded-lg border"
                              style={{
                                backgroundColor: "rgba(34, 211, 238, 0.06)",
                                borderColor: "rgba(34, 211, 238, 0.22)",
                                color: "#BAE6FD",
                              }}
                            >
                              {voiceStatus.recommended_reason}
                            </div>
                          )}

                          <div className="grid grid-cols-1 sm:grid-cols-2 gap-1.5">
                            {(voiceStatus.stt_tiers ?? []).map((tier) => {
                              const isSelected =
                                selectedSttTier === tier.id ||
                                (selectedSttTier === "auto" && activeSttTier === tier.id);
                              const isTierDownloading = installingSttTier === tier.id;
                              return (
                                <div
                                  key={tier.id}
                                  className="rounded-lg border p-2 flex flex-col justify-between gap-1.5 transition"
                                  style={{
                                    backgroundColor: isSelected
                                      ? "rgba(16, 185, 129, 0.10)"
                                      : "var(--bg-surface)",
                                    borderColor: isSelected
                                      ? "rgba(52, 211, 153, 0.45)"
                                      : "var(--border-subtle)",
                                  }}
                                >
                                  <div className="space-y-0.5">
                                    <div className="flex items-center justify-between gap-1">
                                      <span className="text-[11px] font-semibold truncate">
                                        {tier.name}
                                      </span>
                                      <span className="text-[9px] font-mono px-1.5 py-0.5 rounded bg-slate-800/80 text-slate-300 shrink-0">
                                        {tier.size_mb} MB · {tier.license}
                                      </span>
                                    </div>
                                    <div className="text-[9.5px] text-cyan-300/85">
                                      {tier.tier_label} · {tier.languages}
                                    </div>
                                    <div
                                      className="text-[9.5px] leading-snug"
                                      style={{ color: "var(--text-muted)" }}
                                    >
                                      {tier.description}
                                    </div>
                                  </div>
                                  <div className="flex items-center justify-between gap-1.5 pt-0.5">
                                    <div className="flex items-center gap-1">
                                      {tier.recommended && (
                                        <span className="text-[9px] px-1.5 py-0.5 rounded bg-cyan-500/15 text-cyan-300 border border-cyan-500/30 font-mono">
                                          Recommended
                                        </span>
                                      )}
                                      {tier.installed && (
                                        <span className="text-[9px] px-1.5 py-0.5 rounded bg-emerald-500/15 text-emerald-300 border border-emerald-500/30 font-mono">
                                          Installed
                                        </span>
                                      )}
                                    </div>
                                    {tier.installed ? (
                                      <button
                                        type="button"
                                        onClick={() => void patchVoiceConfig({ stt_engine: tier.id })}
                                        className={`px-2 py-0.5 rounded-md text-[10px] font-semibold cursor-pointer ${
                                          isSelected
                                            ? "bg-emerald-500/25 text-emerald-200 border border-emerald-400/40"
                                            : "border border-slate-700 text-slate-300 hover:border-cyan-400/40"
                                        }`}
                                      >
                                        {isSelected ? "Active" : "Use"}
                                      </button>
                                    ) : (
                                      <button
                                        type="button"
                                        disabled={voiceStatus.downloading || isTierDownloading}
                                        onClick={async () => {
                                          setInstallingSttTier(tier.id);
                                          try {
                                            const st = await api.voiceInstallSttTier(tier.id);
                                            setVoiceStatus(st);
                                            await patchVoiceConfig({ stt_engine: tier.id });
                                            pushToast(`${tier.name} installed & activated!`, "success");
                                          } catch (e) {
                                            pushToast(`Failed installing ${tier.name}: ${String(e)}`, "error");
                                          } finally {
                                            setInstallingSttTier(null);
                                          }
                                        }}
                                        className="px-2 py-0.5 rounded-md text-[10px] font-semibold bg-cyan-400/20 text-cyan-200 border border-cyan-400/40 hover:bg-cyan-400/30 cursor-pointer disabled:opacity-50"
                                      >
                                        {isTierDownloading ? "Installing..." : `Install (${tier.size_mb} MB)`}
                                      </button>
                                    )}
                                  </div>
                                </div>
                              );
                            })}
                          </div>

                          {/* Language, Noise Suppression & Adaptive Smart Turn Controls */}
                          <div className="grid grid-cols-1 sm:grid-cols-3 gap-2 pt-1">
                            <div className="space-y-1">
                              <span className="text-[10px]" style={{ color: "var(--text-muted)" }}>
                                Spoken Language
                              </span>
                              <HoloSelect
                                value={voiceStatus.config.language ?? "auto"}
                                options={VOICE_LANGUAGE_OPTIONS}
                                onChange={(val) => void patchVoiceConfig({ language: val })}
                                size="sm"
                                accentBorder
                                className="w-full rounded-lg"
                                ariaLabel="Voice Recognition Language"
                              />
                            </div>
                            <div className="space-y-1">
                              <span className="text-[10px]" style={{ color: "var(--text-muted)" }}>
                                CPU Noise Suppression
                              </span>
                              <HoloSelect
                                value={voiceStatus.config.noise_suppression ?? "auto"}
                                options={VOICE_NOISE_OPTIONS}
                                onChange={(val) => void patchVoiceConfig({ noise_suppression: val })}
                                size="sm"
                                accentBorder
                                className="w-full rounded-lg"
                                ariaLabel="Noise Suppression Mode"
                              />
                            </div>
                            <div className="space-y-1">
                              <span className="text-[10px]" style={{ color: "var(--text-muted)" }}>
                                Turn Pause Detection
                              </span>
                              <HoloSelect
                                value={voiceStatus.config.turn_detection_mode ?? "smart"}
                                options={VOICE_TURN_OPTIONS}
                                onChange={(val) => void patchVoiceConfig({ turn_detection_mode: val })}
                                size="sm"
                                accentBorder
                                className="w-full rounded-lg"
                                ariaLabel="Turn Detection Mode"
                              />
                            </div>
                          </div>

                          {/* Vocabulary Biasing, Two-Pass Escalation & Offline Local Models Directory */}
                          <div className="grid grid-cols-1 sm:grid-cols-2 gap-2 pt-0.5">
                            <label className="flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-lg border cursor-pointer text-[10.5px]" style={{ borderColor: "var(--border-subtle)", backgroundColor: "var(--bg-surface)" }}>
                              <div>
                                <div className="font-medium">Dynamic Pulse Vocabulary Biasing</div>
                                <div className="text-[9.5px]" style={{ color: "var(--text-muted)" }}>
                                  Biases commands toward your active tabs, storyboards &amp; tools (100% local)
                                </div>
                              </div>
                              <input
                                type="checkbox"
                                checked={voiceStatus.config.dynamic_vocab_biasing ?? true}
                                onChange={(e) =>
                                  void patchVoiceConfig({ dynamic_vocab_biasing: e.target.checked })
                                }
                                className="accent-cyan-400"
                              />
                            </label>
                            <label className="flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-lg border cursor-pointer text-[10.5px]" style={{ borderColor: "var(--border-subtle)", backgroundColor: "var(--bg-surface)" }}>
                              <div>
                                <div className="font-medium">Two-Pass Confidence Escalation</div>
                                <div className="text-[9.5px]" style={{ color: "var(--text-muted)" }}>
                                  Re-checks uncertain clips on a secondary installed multilingual STT tier
                                </div>
                              </div>
                              <input
                                type="checkbox"
                                checked={voiceStatus.config.two_pass_escalation ?? false}
                                onChange={(e) =>
                                  void patchVoiceConfig({ two_pass_escalation: e.target.checked })
                                }
                                className="accent-cyan-400"
                              />
                            </label>
                          </div>

                          <div className="flex flex-wrap items-center gap-2 pt-0.5">
                            <input
                              type="text"
                              value={modelsDirDraft || voiceStatus.config.models_dir_override || ""}
                              onChange={(e) => setModelsDirDraft(e.target.value)}
                              placeholder={`Offline models dir (default: ${voiceStatus.resolved_models_dir ?? "AppData/voice/models"})`}
                              className="flex-1 min-w-[200px] px-2.5 py-1 rounded-lg border text-[10.5px] font-mono outline-none focus:border-cyan-400/50"
                              style={{
                                backgroundColor: "var(--bg-surface)",
                                borderColor: "var(--border-subtle)",
                              }}
                            />
                            <button
                              type="button"
                              onClick={() => {
                                const cleaned = modelsDirDraft.trim();
                                void patchVoiceConfig({
                                  models_dir_override: cleaned ? cleaned : null,
                                });
                                setModelsDirDraft("");
                              }}
                              className="px-2.5 py-1 rounded-lg border text-[10.5px] font-semibold text-cyan-300 hover:bg-cyan-500/15 cursor-pointer"
                              style={{ borderColor: "rgba(34,211,238,0.35)" }}
                            >
                              Set Offline Dir
                            </button>
                          </div>
                        </div>

                        {/* Microphone Input Selector + Live 3.5s Speech Detection Diagnostic */}
                        <div
                          className="p-2.5 rounded-xl border space-y-2"
                          style={{
                            backgroundColor: "var(--bg-canvas)",
                            borderColor: "var(--border-subtle)",
                          }}
                        >
                          <div className="flex flex-wrap items-center justify-between gap-2">
                            <div className="flex items-center gap-1.5 text-[11px] font-medium">
                              <Mic className="w-3.5 h-3.5 text-cyan-400" />
                              <span>Microphone Input &amp; Live Detection Test</span>
                            </div>
                            <div className="flex items-center gap-1.5">
                              <button
                                type="button"
                                onClick={() =>
                                  void api.voiceListInputDevices().then(setInputDevices).catch(() => {})
                                }
                                className="px-2 py-1 rounded-lg border text-[10px] hover:border-cyan-400/50 transition-colors cursor-pointer"
                                style={{ borderColor: "var(--border-subtle)" }}
                                title="Refresh Windows microphones"
                              >
                                <RefreshCw className="w-3 h-3" />
                              </button>
                              <button
                                type="button"
                                disabled={testingMic}
                                onClick={async () => {
                                  setTestingMic(true);
                                  setMicTestResult(null);
                                  pushToast(
                                    "Listening for 3.5 seconds — speak a normal sentence now...",
                                    "info"
                                  );
                                  try {
                                    const res = await api.voiceTestMic(3.5);
                                    setMicTestResult(res);
                                  } catch (e) {
                                    pushToast(`Mic test failed: ${String(e)}`, "error");
                                  } finally {
                                    setTestingMic(false);
                                  }
                                }}
                                className="flex items-center gap-1 px-2.5 py-1 rounded-lg text-[10.5px] font-semibold transition-colors cursor-pointer disabled:opacity-50"
                                style={{
                                  backgroundColor: testingMic
                                    ? "rgba(244, 63, 94, 0.2)"
                                    : "rgba(16, 185, 129, 0.16)",
                                  border: testingMic
                                    ? "1px solid rgba(244, 63, 94, 0.5)"
                                    : "1px solid rgba(16, 185, 129, 0.4)",
                                  color: testingMic ? "#FDA4AF" : "#6EE7B7",
                                }}
                              >
                                <Mic className="w-3 h-3" />
                                {testingMic ? "Listening (3.5s)..." : "Test Mic & Speech (3.5s)"}
                              </button>
                            </div>
                          </div>

                          <HoloSelect
                            value={voiceStatus.config.input_device ?? ""}
                            options={[
                              {
                                value: "",
                                label: "System Default Microphone (Auto-Select)",
                                dotColor: "#22D3EE",
                                meta: "Auto",
                              },
                              ...inputDevices.map((d) => ({
                                value: d.name,
                                label: d.name,
                                dotColor: d.is_default ? "#34D399" : "#94A3B8",
                                meta: `${Math.round(d.sample_rate / 1000)}kHz · ${d.channels}ch`,
                              })),
                            ]}
                            onChange={(val) =>
                              void patchVoiceConfig({ input_device: val ? val : null })
                            }
                            size="sm"
                            accentBorder
                            className="w-full rounded-xl"
                            ariaLabel="Microphone Input Device"
                          />

                          {micTestResult && (
                            <div
                              className="rounded-lg border p-2.5 space-y-1 text-[10.5px]"
                              style={{
                                backgroundColor: "rgba(6, 182, 212, 0.06)",
                                borderColor: micTestResult.transcript
                                  ? "rgba(52, 211, 153, 0.35)"
                                  : "rgba(251, 191, 36, 0.35)",
                              }}
                            >
                              <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[9.5px] opacity-80">
                                <span>
                                  {micTestResult.device_name} · {micTestResult.native_sample_rate}Hz{" "}
                                  {micTestResult.channels}ch · {micTestResult.stt_engine.toUpperCase()} ({micTestResult.asr_ms}ms)
                                </span>
                                <span>
                                  Peak {micTestResult.peak_dbfs} dBFS · SNR {micTestResult.snr_db} dB
                                </span>
                              </div>
                              <div className="text-[11px] font-medium text-cyan-200">
                                Heard:{" "}
                                {micTestResult.transcript ? (
                                  <span className="text-emerald-300">“{micTestResult.transcript}”</span>
                                ) : (
                                  <span className="text-amber-300">(no speech detected)</span>
                                )}
                              </div>
                              <div className="text-[10px] opacity-75">{micTestResult.diagnosis}</div>
                            </div>
                          )}
                        </div>
                      </div>

                      {voiceStatus.downloading && (
                        <div className="space-y-1">
                          <div className="flex justify-between text-[10.5px] font-mono text-cyan-300">
                            <span>{voiceStatus.download_stage ?? "Downloading CPU Voice Pack..."}</span>
                            <span>{Math.round(voiceStatus.download_percent)}%</span>
                          </div>
                          <div className="h-1.5 rounded-full bg-slate-800 overflow-hidden">
                            <div
                              className="h-full bg-gradient-to-r from-cyan-400 to-emerald-400 transition-all duration-200"
                              style={{ width: `${Math.max(4, voiceStatus.download_percent)}%` }}
                            />
                          </div>
                        </div>
                      )}

                      <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                        <div className="space-y-1">
                          <span className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                            {isPocketEngine
                              ? "British RP & Cloned Voice (Kyutai Pocket TTS)"
                              : "British Neural Voice (Kokoro-82M)"}
                          </span>
                          <HoloSelect
                            value={
                              activeVoiceOptions.some((o) => o.value === voiceStatus.config.voice_id)
                                ? voiceStatus.config.voice_id
                                : activeVoiceOptions[0]?.value ?? "pocket_butler"
                            }
                            options={activeVoiceOptions}
                            onChange={(val) => void patchVoiceConfig({ voice_id: val })}
                            size="sm"
                            accentBorder
                            className="w-full rounded-xl"
                            ariaLabel="DARWIN Voice Timbre"
                          />
                        </div>

                        <div className="space-y-1">
                          <span className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                            Spoken Character &amp; Persona
                          </span>
                          <HoloSelect
                            value={voiceStatus.config.persona}
                            options={VOICE_PERSONA_OPTIONS}
                            onChange={(val) => void patchVoiceConfig({ persona: val })}
                            size="sm"
                            accentBorder
                            className="w-full rounded-xl"
                            ariaLabel="DARWIN Voice Persona"
                          />
                        </div>
                      </div>

                      {/* Authentic J.A.R.V.I.S. Studio Dataset Distiller (HuggingFace derekurban2001/jarvis-voice-samples) */}
                      {isPocketEngine && (
                        <div
                          className="rounded-xl border p-2.5 flex flex-wrap items-center justify-between gap-2"
                          style={{
                            backgroundColor: "rgba(34, 211, 238, 0.06)",
                            borderColor: voiceStatus.jarvis_installed
                              ? "rgba(52, 211, 153, 0.35)"
                              : "rgba(34, 211, 238, 0.3)",
                          }}
                        >
                          <div className="space-y-0.5 min-w-0">
                            <div className="text-[11px] font-semibold flex items-center gap-1.5">
                              <span>Authentic J.A.R.V.I.S. Studio Voice (HuggingFace 81 dB SNR)</span>
                              {voiceStatus.jarvis_installed && (
                                <span className="px-1.5 py-0.5 rounded text-[9px] font-mono bg-emerald-500/20 text-emerald-300">
                                  3 Studio Profiles Ready
                                </span>
                              )}
                            </div>
                            <div className="text-[10px] opacity-70">
                              Distills dry 81 dB SNR 48 kHz Paul Bettany studio samples from{" "}
                              <span className="font-mono text-cyan-300">derekurban2001/jarvis-voice-samples</span>{" "}
                              into 15s Pocket TTS Mimi speaker-conditioning masters (~2.5 MB).
                            </div>
                          </div>
                          <button
                            type="button"
                            disabled={installingJarvis || voiceStatus.downloading}
                            onClick={async () => {
                              setInstallingJarvis(true);
                              try {
                                const st = await api.voiceInstallJarvisDataset();
                                setVoiceStatus(st);
                                pushToast(
                                  "Authentic J.A.R.V.I.S. HF studio voice distilled & activated! Click Test Voice to audition.",
                                  "success"
                                );
                              } catch (e) {
                                pushToast(`J.A.R.V.I.S. dataset distill failed: ${String(e)}`, "error");
                              } finally {
                                setInstallingJarvis(false);
                              }
                            }}
                            className="px-2.5 py-1.5 rounded-lg text-[10.5px] font-semibold flex items-center gap-1.5 transition-colors cursor-pointer disabled:opacity-50 shrink-0"
                            style={{
                              backgroundColor: "rgba(34, 211, 238, 0.18)",
                              border: "1px solid rgba(34, 211, 238, 0.4)",
                              color: "#67E8F9",
                            }}
                          >
                            <Download className="w-3 h-3" />
                            {installingJarvis
                              ? "Distilling..."
                              : voiceStatus.jarvis_installed
                                ? "Rebuild J.A.R.V.I.S. Voice"
                                : "Install J.A.R.V.I.S. Voice (2.5 MB)"}
                          </button>
                        </div>
                      )}

                      {/* Zero-Shot Custom Voice Cloner (Kyutai Pocket TTS Mimi Encoder) */}
                      {isPocketEngine && (
                        <div
                          className="rounded-xl border p-3 space-y-2.5"
                          style={{
                            backgroundColor: "var(--bg-canvas)",
                            borderColor: "rgba(192, 132, 252, 0.25)",
                          }}
                        >
                          <div className="flex flex-wrap items-center justify-between gap-2">
                            <div>
                              <div className="text-[11.5px] font-semibold text-purple-200 flex items-center gap-1.5">
                                <Upload className="w-3.5 h-3.5 text-purple-400" />
                                Zero-Shot Custom Voice Cloner (Local CPU)
                              </div>
                              <div className="text-[10px] mt-0.5" style={{ color: "var(--text-muted)" }}>
                                Import any clean 5–12s voice clip (.wav, .mp3, .m4a, .flac). Pocket TTS normalizes &amp; clones its exact timbre and cadence locally in ~1.2s, cached for instant ~60ms streaming.
                              </div>
                            </div>
                          </div>

                          <div className="flex flex-wrap items-center gap-2">
                            <input
                              value={cloneVoiceName}
                              onChange={(e) => setCloneVoiceName(e.target.value)}
                              placeholder="Voice label (e.g., Studio Butler)"
                              className="flex-1 min-w-[150px] rounded-lg border px-2.5 py-1.5 text-[11px] outline-none"
                              style={{
                                backgroundColor: "var(--bg-surface)",
                                borderColor: "var(--border-subtle)",
                              }}
                            />
                            <label
                              className={`px-3 py-1.5 rounded-lg border text-[11px] font-semibold flex items-center gap-1.5 transition ${
                                cloningVoice
                                  ? "opacity-50 pointer-events-none"
                                  : "cursor-pointer text-purple-200 hover:bg-purple-500/15"
                              }`}
                              style={{ borderColor: "rgba(192,132,252,0.45)" }}
                            >
                              <Upload className="w-3.5 h-3.5 text-purple-300" />
                              {cloningVoice ? "Cloning..." : "Clone Audio Clip"}
                              <input
                                type="file"
                                accept="audio/*,.wav,.mp3,.m4a,.ogg,.flac"
                                className="hidden"
                                onChange={(e) => {
                                  const f = e.target.files?.[0];
                                  e.target.value = "";
                                  void handleImportCustomVoiceFile(f);
                                }}
                              />
                            </label>
                          </div>

                          {(voiceStatus.custom_voices ?? []).length > 0 && (
                            <div className="space-y-1.5 pt-1">
                              {voiceStatus.custom_voices.map((cv) => {
                                const cid = `custom:${cv.id}`;
                                const isActive = voiceStatus.config.voice_id === cid;
                                return (
                                  <div
                                    key={cv.id}
                                    className="flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-lg border text-[11px]"
                                    style={{
                                      backgroundColor: isActive
                                        ? "rgba(192,132,252,0.12)"
                                        : "var(--bg-surface)",
                                      borderColor: isActive
                                        ? "rgba(192,132,252,0.45)"
                                        : "var(--border-subtle)",
                                    }}
                                  >
                                    <button
                                      type="button"
                                      onClick={() =>
                                        void patchVoiceConfig({ tts_engine: "pocket", voice_id: cid })
                                      }
                                      className="flex items-center gap-2 text-left min-w-0 flex-1 cursor-pointer"
                                    >
                                      <span
                                        className={`w-2 h-2 rounded-full shrink-0 ${
                                          isActive ? "bg-purple-400" : "bg-slate-600"
                                        }`}
                                      />
                                      <span className="font-medium truncate">{cv.name}</span>
                                      <span className="font-mono text-[9.5px] text-slate-400 shrink-0">
                                        {cv.duration_secs.toFixed(1)}s · {cv.source_filename}
                                      </span>
                                    </button>
                                    <div className="flex items-center gap-1 shrink-0">
                                      <button
                                        type="button"
                                        title="Audition cloned voice"
                                        onClick={() =>
                                          void api
                                            .voicePreview(cid, voiceStatus.config.speed)
                                            .catch((e) => pushToast(String(e), "error"))
                                        }
                                        className="p-1 rounded-md hover:bg-cyan-500/15 text-cyan-300 cursor-pointer"
                                      >
                                        <Play className="w-3 h-3" />
                                      </button>
                                      <button
                                        type="button"
                                        title="Delete cloned voice"
                                        onClick={async () => {
                                          try {
                                            const st = await api.voiceDeleteCustomVoice(cv.id);
                                            setVoiceStatus(st);
                                            pushToast(`Removed cloned voice "${cv.name}"`, "info");
                                          } catch (e) {
                                            pushToast(String(e), "error");
                                          }
                                        }}
                                        className="p-1 rounded-md hover:bg-rose-500/15 text-rose-300 cursor-pointer"
                                      >
                                        <Trash2 className="w-3 h-3" />
                                      </button>
                                    </div>
                                  </div>
                                );
                              })}
                            </div>
                          )}
                        </div>
                      )}

                      <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
                        <label className="space-y-1">
                          <span className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                            Speech Speed ({voiceStatus.config.speed.toFixed(2)}x)
                          </span>
                          <input
                            type="range"
                            min={0.8}
                            max={1.35}
                            step={0.02}
                            value={voiceStatus.config.speed}
                            onChange={(e) => void patchVoiceConfig({ speed: Number(e.target.value) })}
                            className="w-full accent-cyan-400 mt-1"
                          />
                        </label>

                        <label className="space-y-1">
                          <span className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                            Voice Volume ({Math.round(voiceStatus.config.volume * 100)}%)
                          </span>
                          <input
                            type="range"
                            min={0.2}
                            max={1.0}
                            step={0.05}
                            value={voiceStatus.config.volume}
                            onChange={(e) => void patchVoiceConfig({ volume: Number(e.target.value) })}
                            className="w-full accent-cyan-400 mt-1"
                          />
                        </label>

                        <label className="space-y-1">
                          <span className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                            Follow-Up Listen ({voiceStatus.config.follow_up_window_secs}s)
                          </span>
                          <input
                            type="range"
                            min={4}
                            max={30}
                            step={1}
                            value={voiceStatus.config.follow_up_window_secs}
                            onChange={(e) =>
                              void patchVoiceConfig({ follow_up_window_secs: Number(e.target.value) })
                            }
                            className="w-full accent-cyan-400 mt-1"
                          />
                        </label>
                      </div>

                      <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                        <label className="space-y-1">
                          <span className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                            Wake Phrase (Standby Mode)
                          </span>
                          <input
                            value={voiceStatus.config.wake_phrase}
                            onChange={(e) => void patchVoiceConfig({ wake_phrase: e.target.value })}
                            placeholder="Hey Darwin"
                            className="w-full rounded-xl border px-3 py-1.5 font-mono text-[11px] outline-none"
                            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                          />
                        </label>

                        <label className="space-y-1">
                          <span className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                            Global Voice Hotkey (OS-Wide)
                          </span>
                          <input
                            value={voiceStatus.config.global_voice_hotkey}
                            onChange={(e) =>
                              void patchVoiceConfig({ global_voice_hotkey: e.target.value })
                            }
                            placeholder="Ctrl+Shift+V"
                            className="w-full rounded-xl border px-3 py-1.5 font-mono text-[11px] outline-none"
                            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                          />
                        </label>
                      </div>

                      {/* Full-Duplex Barge-In Acoustic Tuning (Headphones + Speakers) */}
                      <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                        <div className="space-y-1">
                          <span className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                            WebRTC AEC3 + WASAPI Loopback Profile
                          </span>
                          <div className="grid grid-cols-4 gap-1">
                            {(
                              [
                                { id: "auto", label: "Auto AEC3", hint: "WASAPI" },
                                { id: "headphones", label: "Headset", hint: "~80ms cut" },
                                { id: "speakers", label: "Speakers", hint: "0%-Mute" },
                                { id: "safe", label: "Safe", hint: "No cut" },
                              ] as const
                            ).map((opt) => {
                              const active =
                                (voiceStatus.config.audio_output_profile ?? "auto") === opt.id;
                              return (
                                <button
                                  key={opt.id}
                                  type="button"
                                  onClick={() =>
                                    void patchVoiceConfig({ audio_output_profile: opt.id })
                                  }
                                  className="px-2 py-1.5 rounded-xl border text-center cursor-pointer transition-all"
                                  style={{
                                    backgroundColor: active
                                      ? "rgba(34, 211, 238, 0.14)"
                                      : "var(--bg-canvas)",
                                    borderColor: active
                                      ? "rgba(34, 211, 238, 0.45)"
                                      : "var(--border-subtle)",
                                  }}
                                >
                                  <div className="text-[10.5px] font-semibold leading-tight">
                                    {opt.label}
                                  </div>
                                  <div className="text-[9px] opacity-65">{opt.hint}</div>
                                </button>
                              );
                            })}
                          </div>
                        </div>

                        <div className="space-y-1">
                          <span className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                            Mid-Sentence Barge-In Sensitivity
                          </span>
                          <div className="grid grid-cols-3 gap-1">
                            {(
                              [
                                { id: "high", label: "High", hint: "Fastest" },
                                { id: "balanced", label: "Balanced", hint: "Recommended" },
                                { id: "low", label: "Low", hint: "Loud rooms" },
                              ] as const
                            ).map((opt) => {
                              const active =
                                (voiceStatus.config.barge_in_sensitivity ?? "balanced") === opt.id;
                              return (
                                <button
                                  key={opt.id}
                                  type="button"
                                  onClick={() =>
                                    void patchVoiceConfig({ barge_in_sensitivity: opt.id })
                                  }
                                  className="px-2 py-1.5 rounded-xl border text-center cursor-pointer transition-all"
                                  style={{
                                    backgroundColor: active
                                      ? "rgba(52, 211, 153, 0.14)"
                                      : "var(--bg-canvas)",
                                    borderColor: active
                                      ? "rgba(52, 211, 153, 0.45)"
                                      : "var(--border-subtle)",
                                  }}
                                >
                                  <div className="text-[10.5px] font-semibold leading-tight">
                                    {opt.label}
                                  </div>
                                  <div className="text-[9px] opacity-65">{opt.hint}</div>
                                </button>
                              );
                            })}
                          </div>
                        </div>
                      </div>

                      <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                        {[
                          {
                            key: "wake_word_enabled" as const,
                            title: `"${voiceStatus.config.wake_phrase}" Wake Word`,
                            desc: "Relax into ultra-low-CPU standby after follow-up timeout",
                          },
                          {
                            key: "barge_in_enabled" as const,
                            title: "Full-Duplex Mid-Sentence Barge-In",
                            desc: "Talk over DARWIN anytime — NLMS echo cancel, <6ms fade-out & zero lost first words",
                          },
                          {
                            key: "holo_dsp" as const,
                            title: "Transparent J.A.R.V.I.S. Studio Console",
                            desc: "Crisp British RP clarity (3.1 kHz), clean 75 Hz HPF & delicate holo micro-air (zero muddy bass)",
                          },
                          {
                            key: "expressive_prosody" as const,
                            title: "Emotional Tone & Human Cadence",
                            desc: "Adapts warmth, dry wit, urgency & natural breath pauses per sentence",
                          },
                          {
                            key: "auto_speak_replies" as const,
                            title: "Stream Spoken Replies",
                            desc: "Speak clause-by-clause while DARWIN generates tokens",
                          },
                        ].map((item) => (
                          <label
                            key={item.key}
                            className="flex items-center justify-between p-2.5 rounded-xl border cursor-pointer"
                            style={{
                              backgroundColor: "var(--bg-canvas)",
                              borderColor: "var(--border-subtle)",
                            }}
                          >
                            <div>
                              <div className="font-medium text-[11px]">{item.title}</div>
                              <div className="text-[10px] opacity-65">{item.desc}</div>
                            </div>
                            <input
                              type="checkbox"
                              checked={voiceStatus.config[item.key]}
                              onChange={(e) =>
                                void patchVoiceConfig({ [item.key]: e.target.checked })
                              }
                              className="w-4 h-4 accent-cyan-400"
                            />
                          </label>
                        ))}
                      </div>
                    </div>
                  )}

                  {/* Pulse-NOCA Full App & WebView2 Control Engine (NVIDIA-NOCA Architecture · 0 MB GPU VRAM) */}
                  {nocaStatus && (
                    <div
                      className="p-4 rounded-2xl border space-y-3.5"
                      style={{
                        backgroundColor: "var(--bg-elevated)",
                        borderColor: "rgba(34, 211, 238, 0.25)",
                      }}
                    >
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex items-center gap-2.5">
                          <div
                            className="w-8 h-8 rounded-xl flex items-center justify-center"
                            style={{
                              backgroundColor: "rgba(34, 211, 238, 0.14)",
                              color: "#22D3EE",
                            }}
                          >
                            <Crosshair className="w-4 h-4" />
                          </div>
                          <div>
                            <div className="text-[12px] font-semibold flex items-center gap-2">
                              Pulse-NOCA Full App Control Engine
                              <span
                                className="px-1.5 py-0.5 rounded text-[9px] font-mono"
                                style={{
                                  backgroundColor: "rgba(16, 185, 129, 0.15)",
                                  color: "#34D399",
                                }}
                              >
                                0 MB GPU VRAM
                              </span>
                            </div>
                            <div className="text-[10px]" style={{ color: "var(--text-muted)" }}>
                              NVIDIA-NOCA architecture: observation-bound UI &amp; WebView2 control, password redaction, and instant ESC kill switch.
                            </div>
                          </div>
                        </div>

                        <div className="flex items-center gap-1.5">
                          <button
                            type="button"
                            onClick={() => {
                              void api.copyTextToClipboard(nocaStatus.http_endpoint);
                              pushToast(`Copied NOCA bridge URL: ${nocaStatus.http_endpoint}`, "success");
                            }}
                            className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg border font-mono text-[10px] hover:border-cyan-400/50 transition-colors"
                            style={{
                              backgroundColor: "var(--bg-canvas)",
                              borderColor: "var(--border-subtle)",
                              color: "#67E8F9",
                            }}
                            title="Copy NVIDIA-NOCA local HTTP controller endpoint"
                          >
                            <Copy className="w-3 h-3" />
                            {nocaStatus.http_endpoint}
                          </button>
                          <button
                            type="button"
                            disabled={nocaTesting}
                            onClick={async () => {
                              setNocaTesting(true);
                              try {
                                const obs = await api.nocaObserve("app");
                                const summary = String(obs.summary ?? "Observed live Pulse UI.");
                                setNocaTestSummary(summary);
                                pushToast(summary, "success");
                                void api.nocaGetStatus().then(setNocaStatus).catch(() => {});
                              } catch (e) {
                                setNocaTestSummary(`Error: ${String(e)}`);
                                pushToast(`NOCA Observe failed: ${String(e)}`, "error");
                              } finally {
                                setNocaTesting(false);
                              }
                            }}
                            className="flex items-center gap-1 px-2.5 py-1 rounded-lg text-[10px] font-semibold transition-colors"
                            style={{
                              backgroundColor: "rgba(34, 211, 238, 0.16)",
                              border: "1px solid rgba(34, 211, 238, 0.35)",
                              color: "#67E8F9",
                            }}
                          >
                            <Play className="w-3 h-3" />
                            {nocaTesting ? "Scanning..." : "Test Observe UI"}
                          </button>
                        </div>
                      </div>

                      {nocaTestSummary && (
                        <div
                          className="px-3 py-1.5 rounded-lg font-mono text-[10px]"
                          style={{
                            backgroundColor: "rgba(6, 182, 212, 0.1)",
                            border: "1px solid rgba(34, 211, 238, 0.25)",
                            color: "#A5F3FC",
                          }}
                        >
                          {nocaTestSummary}
                        </div>
                      )}

                      {/* Authority Policy Mode */}
                      <div className="space-y-1.5">
                        <div className="text-[11px] font-medium" style={{ color: "var(--text-muted)" }}>
                          Separation-of-Authority Policy (Enforced Outside LLM)
                        </div>
                        <div className="grid grid-cols-3 gap-2">
                          {[
                            {
                              id: "full" as const,
                              label: "Full App Control",
                              desc: "Autonomous click, type, batch & WebView control",
                            },
                            {
                              id: "supervised" as const,
                              label: "Supervised",
                              desc: "Navigation & safe UI; blocks web form clicks",
                            },
                            {
                              id: "read_only" as const,
                              label: "Read-Only",
                              desc: "Observe screen controls only (no clicks/typing)",
                            },
                          ].map((mode) => {
                            const active = nocaStatus.config.policy_mode === mode.id;
                            return (
                              <button
                                key={mode.id}
                                type="button"
                                onClick={() => void patchNocaConfig({ policy_mode: mode.id })}
                                className="text-left p-2.5 rounded-xl border transition-all"
                                style={{
                                  backgroundColor: active
                                    ? "rgba(34, 211, 238, 0.12)"
                                    : "var(--bg-canvas)",
                                  borderColor: active
                                    ? "rgba(34, 211, 238, 0.55)"
                                    : "var(--border-subtle)",
                                }}
                              >
                                <div
                                  className="text-[11px] font-semibold"
                                  style={{ color: active ? "#67E8F9" : "var(--text-primary)" }}
                                >
                                  {mode.label}
                                </div>
                                <div className="text-[9.5px] opacity-65 mt-0.5 leading-snug">
                                  {mode.desc}
                                </div>
                              </button>
                            );
                          })}
                        </div>
                      </div>

                      {/* Controller Toggles */}
                      <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                        {[
                          {
                            key: "highlight_actions" as const,
                            title: "Holographic Action Beacon",
                            desc: "Show cyan target reticle on AI clicks & typing",
                          },
                          {
                            key: "allow_browser_control" as const,
                            title: "Pulse Browser Control",
                            desc: "Observe & interact inside active Browser tabs",
                          },
                          {
                            key: "allow_social_control" as const,
                            title: "Social Spaces Control",
                            desc: "Observe & interact inside active Social WebViews",
                          },
                          {
                            key: "allow_screen_control" as const,
                            title: "Full-Screen OS Click-Anything",
                            desc: "See visible desktop windows & click/type anywhere on screen (ESC aborts)",
                          },
                        ].map((item) => (
                          <label
                            key={item.key}
                            className="flex items-center justify-between gap-2 p-2.5 rounded-xl border cursor-pointer"
                            style={{
                              backgroundColor: "var(--bg-canvas)",
                              borderColor: "var(--border-subtle)",
                            }}
                          >
                            <div>
                              <div className="font-medium text-[11px]">{item.title}</div>
                              <div className="text-[9.5px] opacity-65">{item.desc}</div>
                            </div>
                            <input
                              type="checkbox"
                              checked={Boolean(nocaStatus.config[item.key] ?? true)}
                              onChange={(e) =>
                                void patchNocaConfig({ [item.key]: e.target.checked })
                              }
                              className="w-4 h-4 accent-cyan-400 shrink-0"
                            />
                          </label>
                        ))}
                      </div>

                      {/* Live Evidence Audit Trail */}
                      <div className="space-y-1.5">
                        <div className="flex items-center justify-between">
                          <span className="text-[11px] font-medium" style={{ color: "var(--text-muted)" }}>
                            Verified Action Audit Trail ({nocaStatus.recent_actions.length})
                          </span>
                          {nocaStatus.recent_actions.length > 0 && (
                            <button
                              type="button"
                              onClick={() =>
                                void api.nocaClearAudit().then(setNocaStatus).catch(() => {})
                              }
                              className="text-[10px] hover:underline"
                              style={{ color: "var(--text-muted)" }}
                            >
                              Clear log
                            </button>
                          )}
                        </div>
                        {nocaStatus.recent_actions.length === 0 ? (
                          <div
                            className="px-3 py-2 rounded-xl border text-[10px] opacity-65"
                            style={{
                              backgroundColor: "var(--bg-canvas)",
                              borderColor: "var(--border-subtle)",
                            }}
                          >
                            No NOCA UI actions logged yet. Ask DARWIN to click, navigate, fill, or control any view or tab.
                          </div>
                        ) : (
                          <div
                            className="max-h-36 overflow-y-auto rounded-xl border divide-y"
                            style={{
                              backgroundColor: "var(--bg-canvas)",
                              borderColor: "var(--border-subtle)",
                            }}
                          >
                            {nocaStatus.recent_actions.slice(0, 8).map((a) => (
                              <div
                                key={a.id}
                                className="px-2.5 py-1.5 flex items-center justify-between gap-2 text-[10px]"
                                style={{ borderColor: "var(--border-subtle)" }}
                              >
                                <div className="flex items-center gap-1.5 min-w-0">
                                  <span
                                    className="w-1.5 h-1.5 rounded-full shrink-0"
                                    style={{ backgroundColor: a.ok ? "#34D399" : "#FB7185" }}
                                  />
                                  <span className="font-mono uppercase text-cyan-300 shrink-0">
                                    {a.surface}:{a.action}
                                  </span>
                                  <span className="truncate opacity-80">{a.evidence}</span>
                                </div>
                                <span className="font-mono text-[9px] opacity-55 shrink-0">
                                  {a.duration_ms}ms
                                </span>
                              </div>
                            ))}
                          </div>
                        )}
                      </div>
                    </div>
                  )}
                </div>
              )}

              {activeTab === "vault" && (
                <div className="space-y-6">
                  {/* Auto-Backups & Export */}
                  <section className="space-y-3">
                    <h3
                      className="font-semibold uppercase tracking-wider text-[10.5px] flex items-center gap-1.5"
                      style={{ color: "var(--text-muted)" }}
                    >
                      <Archive className="w-3.5 h-3.5" /> Local SQLite Snapshots &amp; One-Click Export
                    </h3>

                    <div className="flex flex-wrap items-center gap-2">
                      <button
                        type="button"
                        disabled={exporting}
                        onClick={async () => {
                          setExporting(true);
                          try {
                            const snap = await api.createBackupNow();
                            await refreshStudio();
                            pushToast(`Snapshot created: ${snap.file_name}`, "success");
                          } catch (e) {
                            pushToast(String(e), "error");
                          } finally {
                            setExporting(false);
                          }
                        }}
                        className="flex items-center gap-1.5 px-3 py-2 rounded-xl text-white font-semibold cursor-pointer"
                        style={{ backgroundColor: "var(--accent)" }}
                      >
                        <Archive className="w-3.5 h-3.5" /> Backup Snapshot Now
                      </button>
                      <button
                        type="button"
                        disabled={exporting}
                        onClick={async () => {
                          setExporting(true);
                          try {
                            const p = await api.exportWorkspaceZip();
                            pushToast(`Exported ZIP archive → ${p}`, "success");
                          } catch (e) {
                            pushToast(String(e), "error");
                          } finally {
                            setExporting(false);
                          }
                        }}
                        className="flex items-center gap-1.5 px-3 py-2 rounded-xl border font-medium cursor-pointer hover:bg-white/5"
                        style={{ borderColor: "var(--border-subtle)" }}
                      >
                        <Download className="w-3.5 h-3.5 text-cyan-400" /> Export Full ZIP
                      </button>
                      <button
                        type="button"
                        disabled={exporting}
                        onClick={async () => {
                          setExporting(true);
                          try {
                            const p = await api.exportWorkspaceMarkdown();
                            pushToast(`Exported Markdown bundle → ${p}`, "success");
                          } catch (e) {
                            pushToast(String(e), "error");
                          } finally {
                            setExporting(false);
                          }
                        }}
                        className="flex items-center gap-1.5 px-3 py-2 rounded-xl border font-medium cursor-pointer hover:bg-white/5"
                        style={{ borderColor: "var(--border-subtle)" }}
                      >
                        <FileDown className="w-3.5 h-3.5 text-emerald-400" /> Export Markdown
                      </button>
                    </div>

                    {backups.length > 0 && (
                      <div
                        className="rounded-xl border p-2.5 space-y-1 max-h-32 overflow-y-auto font-mono text-[10.5px]"
                        style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                      >
                        {backups.slice(0, 8).map((b) => (
                          <div key={b.file_name} className="flex items-center justify-between opacity-80">
                            <span className="truncate">{b.file_name}</span>
                            <span>{(b.size_bytes / 1024).toFixed(0)} KB</span>
                          </div>
                        ))}
                      </div>
                    )}
                  </section>

                  {/* Named MCP Tokens */}
                  <section className="space-y-2.5 pt-4 border-t" style={{ borderColor: "var(--border-subtle)" }}>
                    <h3
                      className="font-semibold uppercase tracking-wider text-[10.5px] flex items-center gap-1.5"
                      style={{ color: "var(--text-muted)" }}
                    >
                      <KeyRound className="w-3.5 h-3.5" /> Named MCP Server Tokens (Windows Credential Manager)
                    </h3>
                    <div className="flex items-center gap-2">
                      <input
                        value={newSecretName}
                        onChange={(e) => setNewSecretName(e.target.value)}
                        placeholder="Token Name (e.g. GITHUB_TOKEN)"
                        className="w-48 rounded-xl border px-3 py-2 font-mono outline-none"
                        style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                      />
                      <input
                        type="password"
                        value={newSecretVal}
                        onChange={(e) => setNewSecretVal(e.target.value)}
                        placeholder="Secret value..."
                        className="flex-1 rounded-xl border px-3 py-2 font-mono outline-none"
                        style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                      />
                      <button
                        type="button"
                        onClick={async () => {
                          if (!newSecretName.trim() || !newSecretVal.trim()) return;
                          const updated = await api.saveNamedSecret(newSecretName.trim(), newSecretVal.trim());
                          setSecretNames(updated);
                          setNewSecretName("");
                          setNewSecretVal("");
                          pushToast("Saved MCP token in Windows Credential Manager", "success");
                        }}
                        className="px-3.5 py-2 rounded-xl border font-medium cursor-pointer hover:bg-white/10"
                        style={{ borderColor: "var(--border-subtle)" }}
                      >
                        Store
                      </button>
                    </div>
                    {secretNames.length > 0 && (
                      <div className="flex flex-wrap gap-1.5 pt-1">
                        {secretNames.map((n) => (
                          <span
                            key={n}
                            className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg border font-mono text-[10.5px]"
                            style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                          >
                            <KeyRound className="w-3 h-3 text-emerald-400" />
                            {n}
                            <button
                              type="button"
                              onClick={async () => {
                                const updated = await api.saveNamedSecret(n, "");
                                setSecretNames(updated);
                              }}
                              className="opacity-60 hover:text-rose-400 cursor-pointer"
                            >
                              <Trash2 className="w-3 h-3" />
                            </button>
                          </span>
                        ))}
                      </div>
                    )}
                  </section>
                </div>
              )}

              {activeTab === "manual" && <PulseManual />}
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
