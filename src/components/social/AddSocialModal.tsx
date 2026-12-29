import React, { useEffect, useMemo, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { Globe, Layers, Pencil, Plus, ShieldCheck, Users, X } from "lucide-react";
import { backdropVariants, modalVariants, springs } from "../../lib/motion";
import { usePulse } from "../../store/PulseContext";

export const SOCIAL_PLATFORM_PRESETS = [
  { label: "TikTok", platform: "tiktok", url: "https://www.tiktok.com", icon: "music", color: "#FF0050" },
  { label: "Instagram", platform: "instagram", url: "https://www.instagram.com", icon: "instagram", color: "#E1306C" },
  { label: "X / Twitter", platform: "x", url: "https://x.com", icon: "twitter", color: "#E4E4E7" },
  { label: "YouTube Studio", platform: "youtube", url: "https://studio.youtube.com", icon: "youtube", color: "#FF0000" },
  { label: "Facebook", platform: "facebook", url: "https://www.facebook.com", icon: "facebook", color: "#1877F2" },
  { label: "Telegram", platform: "telegram", url: "https://web.telegram.org", icon: "send", color: "#26A5E4" },
  { label: "Threads", platform: "threads", url: "https://www.threads.net", icon: "at-sign", color: "#A855F7" },
  { label: "LinkedIn", platform: "linkedin", url: "https://www.linkedin.com", icon: "linkedin", color: "#0A66C2" },
  { label: "Reddit", platform: "reddit", url: "https://www.reddit.com", icon: "globe", color: "#FF4500" },
  { label: "Discord", platform: "discord", url: "https://discord.com/app", icon: "globe", color: "#5865F2" },
];

const ROLE_CHIPS = ["Personal", "Creator", "Brand", "Agency", "Client", "Alt"];

const COLORS = [
  "#FF0050",
  "#E1306C",
  "#6366F1",
  "#10B981",
  "#1877F2",
  "#F59E0B",
  "#06B6D4",
  "#A855F7",
  "#FF4500",
  "#E4E4E7",
];

function pickDistinctColor(defaultColor: string, existingColors: string[]): string {
  const taken = new Set(existingColors.map((c) => c.toUpperCase()));
  if (!taken.has(defaultColor.toUpperCase())) return defaultColor;
  const fresh = COLORS.find((c) => !taken.has(c.toUpperCase()));
  return fresh ?? defaultColor;
}

export const AddSocialModal: React.FC = () => {
  const {
    addSocialOpen,
    setAddSocialOpen,
    socialModalDraft,
    socialAccounts,
    createSocialAccount,
    updateSocialAccount,
    selectSocialAccount,
  } = usePulse();

  const isEdit = socialModalDraft?.mode === "edit" && Boolean(socialModalDraft.account);
  const editingAccount = isEdit ? socialModalDraft?.account ?? null : null;

  const [name, setName] = useState("");
  const [accountLabel, setAccountLabel] = useState("");
  const [platform, setPlatform] = useState("custom");
  const [icon, setIcon] = useState("globe");
  const [url, setUrl] = useState("");
  const [color, setColor] = useState("#6366F1");
  const [sleepMins, setSleepMins] = useState(15);
  const [submitting, setSubmitting] = useState(false);

  const countsByPlatform = useMemo(() => {
    const map = new Map<string, number>();
    for (const a of socialAccounts) {
      const k = a.platform.toLowerCase();
      map.set(k, (map.get(k) ?? 0) + 1);
    }
    return map;
  }, [socialAccounts]);

  const siblingAccounts = useMemo(() => {
    const p = platform.trim().toLowerCase();
    if (!p || p === "custom") return [];
    return socialAccounts.filter(
      (a) => a.platform.toLowerCase() === p && (!editingAccount || a.id !== editingAccount.id)
    );
  }, [platform, socialAccounts, editingAccount]);

  const applyPlatformPreset = (p: (typeof SOCIAL_PLATFORM_PRESETS)[number]) => {
    const siblings = socialAccounts.filter(
      (a) => a.platform.toLowerCase() === p.platform.toLowerCase()
    );
    const nextNum = siblings.length + 1;
    setPlatform(p.platform);
    setIcon(p.icon);
    setUrl(p.url);
    setColor(
      pickDistinctColor(
        p.color,
        siblings.map((s) => s.color)
      )
    );
    setName(siblings.length === 0 ? p.label : `${p.label} #${nextNum}`);
    setAccountLabel(siblings.length === 0 ? "Main" : siblings.length === 1 ? "Creator" : `Account ${nextNum}`);
  };

  useEffect(() => {
    if (!addSocialOpen) return;
    if (socialModalDraft?.mode === "edit" && socialModalDraft.account) {
      const acc = socialModalDraft.account;
      setName(acc.name);
      setAccountLabel(acc.account_label || "");
      setPlatform(acc.platform);
      setIcon(acc.icon || "globe");
      setUrl(acc.url);
      setColor(acc.color || "#6366F1");
      setSleepMins(acc.auto_sleep_mins ?? 15);
      return;
    }
    if (socialModalDraft?.mode === "add_to_platform" && socialModalDraft.platform) {
      const preset = SOCIAL_PLATFORM_PRESETS.find(
        (p) => p.platform.toLowerCase() === socialModalDraft.platform?.toLowerCase()
      );
      if (preset) {
        applyPlatformPreset(preset);
      } else {
        const siblings = socialAccounts.filter(
          (a) => a.platform.toLowerCase() === socialModalDraft.platform?.toLowerCase()
        );
        const nextNum = siblings.length + 1;
        setPlatform(socialModalDraft.platform);
        setIcon(socialModalDraft.icon || "globe");
        setUrl(socialModalDraft.url || "");
        setColor(
          pickDistinctColor(
            socialModalDraft.color || "#6366F1",
            siblings.map((s) => s.color)
          )
        );
        setName(
          socialModalDraft.name
            ? `${socialModalDraft.name} #${nextNum}`
            : `${socialModalDraft.platform} #${nextNum}`
        );
        setAccountLabel(siblings.length === 1 ? "Alt" : `Account ${nextNum}`);
      }
      setSleepMins(15);
      return;
    }
    setName("");
    setAccountLabel("");
    setPlatform("custom");
    setIcon("globe");
    setUrl("");
    setColor("#6366F1");
    setSleepMins(15);
  }, [addSocialOpen, socialModalDraft]);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim() || !url.trim() || submitting) return;
    setSubmitting(true);
    try {
      if (isEdit && editingAccount) {
        await updateSocialAccount({
          id: editingAccount.id,
          name: name.trim(),
          account_label: accountLabel.trim(),
          url: url.trim(),
          color,
          auto_sleep_mins: sleepMins,
        });
        setAddSocialOpen(false);
        return;
      }
      const created = await createSocialAccount({
        name: name.trim(),
        platform: platform.trim() || "custom",
        account_label: accountLabel.trim() || undefined,
        url: url.trim(),
        icon: icon || "globe",
        color,
        auto_sleep_mins: sleepMins,
      });
      setAddSocialOpen(false);
      if (created) {
        selectSocialAccount(created.id);
      }
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <AnimatePresence>
      {addSocialOpen && (
        <motion.div
          key="add-social-backdrop"
          variants={backdropVariants}
          initial="initial"
          animate="animate"
          exit="exit"
          className="fixed inset-0 z-50 flex items-center justify-center p-4"
          style={{ backgroundColor: "rgba(0,0,0,0.65)", backdropFilter: "blur(10px)" }}
          onClick={() => setAddSocialOpen(false)}
        >
          <motion.div
            key="add-social-dialog"
            variants={modalVariants}
            initial="initial"
            animate="animate"
            exit="exit"
            className="w-full max-w-xl rounded-2xl border overflow-hidden"
            style={{
              backgroundColor: "var(--bg-elevated)",
              borderColor: "var(--border-strong)",
              boxShadow: "var(--shadow-elevated)",
            }}
            onClick={(e) => e.stopPropagation()}
          >
            {/* Header */}
            <div
              className="px-5 py-4 border-b flex items-center justify-between"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <div className="flex items-center gap-2.5">
                <span
                  className="w-7 h-7 rounded-xl flex items-center justify-center"
                  style={{ backgroundColor: `${color}26`, color }}
                >
                  {isEdit ? <Pencil className="w-3.5 h-3.5" /> : <Users className="w-3.5 h-3.5" />}
                </span>
                <div>
                  <h2 className="text-sm font-semibold">
                    {isEdit
                      ? `Edit Account · ${editingAccount?.name}`
                      : socialModalDraft?.mode === "add_to_platform"
                        ? `Add Another ${SOCIAL_PLATFORM_PRESETS.find((p) => p.platform === platform)?.label ?? platform} Account`
                        : "Add Social Account or Custom Web App"}
                  </h2>
                  <p className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                    {isEdit
                      ? `Session cookies stay intact in isolated profile ${editingAccount?.profile_dir_key}`
                      : "Every account gets its own isolated WebView2 login & cookie container."}
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => setAddSocialOpen(false)}
                className="opacity-60 hover:opacity-100 cursor-pointer p-1"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <div className="p-5 space-y-4 max-h-[80vh] overflow-y-auto">
              {/* Platform Selector Grid (hidden in Edit mode so platform identity stays bound to session) */}
              {!isEdit && (
                <div className="space-y-2">
                  <div
                    className="flex items-center justify-between text-[11px] font-semibold uppercase tracking-wider"
                    style={{ color: "var(--text-muted)" }}
                  >
                    <span>Select Platform (Multi-Account Supported)</span>
                    <span className="font-mono text-[10px] text-emerald-400 flex items-center gap-1 normal-case font-medium">
                      <ShieldCheck className="w-3 h-3" /> Isolated Sessions
                    </span>
                  </div>
                  <div className="grid grid-cols-2 sm:grid-cols-5 gap-1.5">
                    {SOCIAL_PLATFORM_PRESETS.map((p) => {
                      const existingCount = countsByPlatform.get(p.platform) ?? 0;
                      const selected = platform.toLowerCase() === p.platform;
                      return (
                        <motion.button
                          key={p.platform}
                          type="button"
                          whileTap={{ scale: 0.96 }}
                          transition={springs.snappy}
                          onClick={() => applyPlatformPreset(p)}
                          className="relative px-2 py-2 rounded-xl border text-[11px] font-medium text-center transition-all cursor-pointer hover:brightness-110"
                          style={{
                            backgroundColor: selected ? `${p.color}20` : "var(--bg-surface)",
                            borderColor: selected ? p.color : "var(--border-subtle)",
                          }}
                        >
                          <span
                            className="block w-2 h-2 rounded-full mx-auto mb-1"
                            style={{ backgroundColor: p.color }}
                          />
                          <span className="truncate block">{p.label}</span>
                          {existingCount > 0 && (
                            <span
                              className="absolute top-1 right-1 text-[9px] font-mono px-1 rounded-full"
                              style={{
                                backgroundColor: "var(--bg-canvas)",
                                color: "var(--text-muted)",
                              }}
                              title={`${existingCount} account(s) already added`}
                            >
                              {existingCount}
                            </span>
                          )}
                        </motion.button>
                      );
                    })}
                  </div>
                </div>
              )}

              {/* Existing Sibling Accounts Indicator */}
              {siblingAccounts.length > 0 && (
                <div
                  className="rounded-xl border px-3 py-2 flex items-center justify-between gap-2 text-[11px]"
                  style={{
                    backgroundColor: "var(--bg-surface)",
                    borderColor: "var(--border-subtle)",
                  }}
                >
                  <div className="flex items-center gap-1.5 min-w-0 flex-wrap">
                    <Layers className="w-3.5 h-3.5 shrink-0 text-indigo-400" />
                    <span style={{ color: "var(--text-muted)" }}>Existing on this platform:</span>
                    {siblingAccounts.map((s) => (
                      <span
                        key={s.id}
                        className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-md text-[10.5px] font-medium"
                        style={{ backgroundColor: "var(--bg-canvas)" }}
                      >
                        <span
                          className="w-1.5 h-1.5 rounded-full"
                          style={{ backgroundColor: s.color }}
                        />
                        {s.name}
                        {s.account_label ? (
                          <span className="opacity-60 font-mono text-[9.5px]">{s.account_label}</span>
                        ) : null}
                      </span>
                    ))}
                  </div>
                </div>
              )}

              <form onSubmit={handleSubmit} className="space-y-3.5">
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                  <label className="space-y-1 text-xs">
                    <span style={{ color: "var(--text-muted)" }}>Account Name</span>
                    <input
                      required
                      autoFocus
                      value={name}
                      onChange={(e) => setName(e.target.value)}
                      placeholder="e.g., TikTok Creator or IG Brand"
                      className="w-full rounded-xl border px-3 py-2 outline-none"
                      style={{
                        backgroundColor: "var(--bg-canvas)",
                        borderColor: "var(--border-subtle)",
                      }}
                    />
                  </label>

                  <label className="space-y-1 text-xs">
                    <span style={{ color: "var(--text-muted)" }}>Handle or Role Label</span>
                    <input
                      value={accountLabel}
                      onChange={(e) => setAccountLabel(e.target.value)}
                      placeholder="e.g., @creator, Brand, Personal"
                      className="w-full rounded-xl border px-3 py-2 font-mono text-xs outline-none"
                      style={{
                        backgroundColor: "var(--bg-canvas)",
                        borderColor: "var(--border-subtle)",
                      }}
                    />
                  </label>
                </div>

                {/* Quick Role Chips */}
                <div className="flex items-center gap-1.5 flex-wrap">
                  <span className="text-[10.5px]" style={{ color: "var(--text-muted)" }}>
                    Quick label:
                  </span>
                  {ROLE_CHIPS.map((role) => (
                    <button
                      key={role}
                      type="button"
                      onClick={() => {
                        setAccountLabel(role);
                        const preset = SOCIAL_PLATFORM_PRESETS.find(
                          (p) => p.platform === platform.toLowerCase()
                        );
                        if (!isEdit && preset) {
                          setName(`${preset.label} ${role}`);
                        }
                      }}
                      className="px-2 py-0.5 rounded-lg border text-[10.5px] cursor-pointer hover:bg-white/10 transition-colors"
                      style={{
                        backgroundColor:
                          accountLabel.toLowerCase() === role.toLowerCase()
                            ? "var(--accent-soft)"
                            : "var(--bg-surface)",
                        borderColor:
                          accountLabel.toLowerCase() === role.toLowerCase()
                            ? "var(--accent-border)"
                            : "var(--border-subtle)",
                        color:
                          accountLabel.toLowerCase() === role.toLowerCase()
                            ? "var(--accent-hover)"
                            : "var(--text-secondary)",
                      }}
                    >
                      {role}
                    </button>
                  ))}
                </div>

                <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
                  <label className="sm:col-span-2 space-y-1 text-xs">
                    <span style={{ color: "var(--text-muted)" }}>Start URL</span>
                    <input
                      required
                      value={url}
                      onChange={(e) => setUrl(e.target.value)}
                      placeholder="https://www.tiktok.com"
                      className="w-full rounded-xl border px-3 py-2 font-mono text-xs outline-none"
                      style={{
                        backgroundColor: "var(--bg-canvas)",
                        borderColor: "var(--border-subtle)",
                      }}
                    />
                  </label>

                  <label className="space-y-1 text-xs">
                    <span style={{ color: "var(--text-muted)" }}>Auto-Hibernate</span>
                    <select
                      value={sleepMins}
                      onChange={(e) => setSleepMins(Number(e.target.value))}
                      className="w-full rounded-xl border px-3 py-2 outline-none"
                      style={{
                        backgroundColor: "var(--bg-canvas)",
                        borderColor: "var(--border-subtle)",
                      }}
                    >
                      <option value={0}>Never (Keep Alive)</option>
                      <option value={5}>5 min idle</option>
                      <option value={15}>15 min idle</option>
                      <option value={30}>30 min idle</option>
                      <option value={60}>60 min idle</option>
                      <option value={120}>2 hours idle</option>
                    </select>
                  </label>
                </div>

                <div className="flex items-center justify-between gap-2 pt-1 flex-wrap">
                  <div className="flex items-center gap-1.5">
                    <span className="text-xs mr-1" style={{ color: "var(--text-muted)" }}>
                      Badge Color:
                    </span>
                    {COLORS.map((c) => (
                      <button
                        key={c}
                        type="button"
                        onClick={() => setColor(c)}
                        className="w-5 h-5 rounded-full cursor-pointer transition-transform hover:scale-110"
                        style={{
                          backgroundColor: c,
                          outline: color === c ? `2px solid ${c}` : "none",
                          outlineOffset: 2,
                        }}
                      />
                    ))}
                  </div>
                  <button
                    type="submit"
                    disabled={submitting}
                    className="flex items-center gap-1.5 px-4 py-2 rounded-xl text-xs font-semibold text-white cursor-pointer disabled:opacity-50"
                    style={{ backgroundColor: "var(--accent)" }}
                  >
                    {isEdit ? (
                      <>
                        <Globe className="w-3.5 h-3.5" />
                        Save Profile Changes
                      </>
                    ) : (
                      <>
                        <Plus className="w-3.5 h-3.5" />
                        Create Isolated Account
                      </>
                    )}
                  </button>
                </div>
              </form>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
