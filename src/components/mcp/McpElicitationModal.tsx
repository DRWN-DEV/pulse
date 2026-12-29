import React, { useEffect, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { ExternalLink, ShieldAlert, X } from "lucide-react";
import { backdropVariants, modalVariants } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";

export const McpElicitationModal: React.FC = () => {
  const { pendingElicitation, setPendingElicitation, pushToast } = usePulse();
  const [values, setValues] = useState<Record<string, unknown>>({});
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (!pendingElicitation) {
      setValues({});
      return;
    }
    const defaults: Record<string, unknown> = {};
    const props = pendingElicitation.requested_schema?.properties ?? {};
    for (const [k, def] of Object.entries(props)) {
      if (def.default !== undefined) defaults[k] = def.default;
      else if (def.type === "boolean") defaults[k] = false;
      else if (def.enum && def.enum.length > 0) defaults[k] = def.enum[0];
      else defaults[k] = "";
    }
    setValues(defaults);
  }, [pendingElicitation]);

  const submit = async (action: "accept" | "decline" | "cancel") => {
    if (!pendingElicitation || submitting) return;
    setSubmitting(true);
    try {
      const payload =
        action === "accept"
          ? { action: "accept", content: values }
          : { action };
      await api.resolveMcpElicitation(pendingElicitation.request_id, payload);
      pushToast(
        action === "accept"
          ? `Approved input for ${pendingElicitation.server_name}`
          : `Declined MCP prompt from ${pendingElicitation.server_name}`,
        action === "accept" ? "success" : "info"
      );
      setPendingElicitation(null);
    } catch (e) {
      pushToast(`Failed resolving MCP elicitation: ${String(e)}`, "error");
    } finally {
      setSubmitting(false);
    }
  };

  const propsEntries = Object.entries(pendingElicitation?.requested_schema?.properties ?? {});
  const required = new Set(pendingElicitation?.requested_schema?.required ?? []);

  return (
    <AnimatePresence>
      {pendingElicitation && (
        <motion.div
          variants={backdropVariants}
          initial="initial"
          animate="animate"
          exit="exit"
          className="fixed inset-0 z-50 flex items-center justify-center p-4"
          style={{ backgroundColor: "rgba(0,0,0,0.58)", backdropFilter: "blur(6px)" }}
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
          >
            <div
              className="px-4 py-3 border-b flex items-center justify-between"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <div className="flex items-center gap-2">
                <span className="w-7 h-7 rounded-lg bg-amber-500/15 text-amber-400 flex items-center justify-center">
                  <ShieldAlert className="w-4 h-4" />
                </span>
                <div>
                  <div className="text-xs font-semibold">MCP Server Input Required</div>
                  <div className="text-[10.5px] font-mono opacity-60">
                    {pendingElicitation.server_name} · elicitation/create
                  </div>
                </div>
              </div>
              <button
                type="button"
                onClick={() => void submit("cancel")}
                className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer opacity-70 hover:opacity-100"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <div className="p-4 space-y-3 text-xs">
              <p className="leading-relaxed" style={{ color: "var(--text-primary)" }}>
                {pendingElicitation.message}
              </p>

              {pendingElicitation.url && (
                <div
                  className="p-2.5 rounded-xl border flex items-center justify-between gap-2 font-mono text-[11px]"
                  style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                >
                  <span className="truncate text-indigo-300">{pendingElicitation.url}</span>
                  <a
                    href={pendingElicitation.url}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="p-1 rounded hover:bg-white/10 shrink-0"
                  >
                    <ExternalLink className="w-3.5 h-3.5" />
                  </a>
                </div>
              )}

              {propsEntries.length > 0 && (
                <div className="space-y-2.5 pt-1">
                  {propsEntries.map(([field, schema]) => {
                    const label = schema.title || field;
                    const isReq = required.has(field);
                    const val = values[field];
                    return (
                      <label key={field} className="block space-y-1">
                        <div className="flex items-center justify-between text-[11px]">
                          <span className="font-medium">
                            {label}
                            {isReq && <span className="text-rose-400 ml-0.5">*</span>}
                          </span>
                          {schema.description && (
                            <span className="text-[10px] opacity-55 truncate max-w-[200px]">
                              {schema.description}
                            </span>
                          )}
                        </div>
                        {schema.type === "boolean" ? (
                          <div className="flex items-center gap-2 pt-0.5">
                            <input
                              type="checkbox"
                              checked={Boolean(val)}
                              onChange={(e) =>
                                setValues((prev) => ({ ...prev, [field]: e.target.checked }))
                              }
                              className="accent-indigo-500"
                            />
                            <span className="opacity-75">{Boolean(val) ? "Yes" : "No"}</span>
                          </div>
                        ) : schema.enum && schema.enum.length > 0 ? (
                          <select
                            value={String(val ?? "")}
                            onChange={(e) =>
                              setValues((prev) => ({ ...prev, [field]: e.target.value }))
                            }
                            className="w-full rounded-xl border px-2.5 py-1.5 text-xs outline-none"
                            style={{
                              backgroundColor: "var(--bg-surface)",
                              borderColor: "var(--border-subtle)",
                            }}
                          >
                            {schema.enum.map((opt) => (
                              <option key={opt} value={opt}>
                                {opt}
                              </option>
                            ))}
                          </select>
                        ) : (
                          <input
                            type={
                              schema.type === "number" || schema.type === "integer"
                                ? "number"
                                : "text"
                            }
                            value={String(val ?? "")}
                            onChange={(e) => {
                              const raw = e.target.value;
                              const parsed =
                                schema.type === "number" || schema.type === "integer"
                                  ? raw === ""
                                    ? ""
                                    : Number(raw)
                                  : raw;
                              setValues((prev) => ({ ...prev, [field]: parsed }));
                            }}
                            className="w-full rounded-xl border px-2.5 py-1.5 text-xs outline-none"
                            style={{
                              backgroundColor: "var(--bg-surface)",
                              borderColor: "var(--border-subtle)",
                            }}
                          />
                        )}
                      </label>
                    );
                  })}
                </div>
              )}
            </div>

            <div
              className="px-4 py-3 border-t flex items-center justify-end gap-2"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <button
                type="button"
                disabled={submitting}
                onClick={() => void submit("decline")}
                className="px-3 py-1.5 rounded-xl border text-xs cursor-pointer hover:bg-white/5"
                style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
              >
                Decline
              </button>
              <button
                type="button"
                disabled={submitting}
                onClick={() => void submit("accept")}
                className="px-3.5 py-1.5 rounded-xl text-xs font-semibold text-white cursor-pointer"
                style={{ backgroundColor: "var(--accent)" }}
              >
                Confirm &amp; Send
              </button>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
