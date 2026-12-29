import React, { useEffect, useMemo, useRef, useState } from "react";
import { AppWindow, ChevronDown, ChevronUp, Pin, RefreshCw } from "lucide-react";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";

interface SandboxedWidgetFrameProps {
  title?: string;
  html?: string;
  serverId?: string;
  resourceUri?: string;
  badge?: string;
  defaultHeight?: number;
  allowPinToStoryboard?: boolean;
  className?: string;
}

function buildWrappedSrcDoc(rawHtml: string, frameId: string): string {
  const bridgeScript = `
<script>
(function() {
  const FRAME_ID = ${JSON.stringify(frameId)};
  const pending = new Map();
  let seq = 1;
  window.addEventListener("message", function(ev) {
    const d = ev.data;
    if (!d || d.frameId !== FRAME_ID || d.jsonrpc !== "2.0" || !d.id) return;
    const h = pending.get(d.id);
    if (!h) return;
    pending.delete(d.id);
    if (d.error) h.reject(new Error(d.error.message || "RPC error"));
    else h.resolve(d.result);
  });
  function rpc(method, params) {
    return new Promise(function(resolve, reject) {
      const id = "w-" + (seq++);
      pending.set(id, { resolve, reject });
      window.parent.postMessage({ jsonrpc: "2.0", id: id, frameId: FRAME_ID, method: method, params: params || {} }, "*");
    });
  }
  window.pulseBridge = {
    notify: function(message) { return rpc("pulse/notify", { message: String(message || "") }); },
    copy: function(text) { return rpc("pulse/copy", { text: String(text || "") }); },
    callTool: function(name, args) { return rpc("tools/call", { name: name, arguments: args || {} }); },
    request: rpc
  };
  function reportHeight() {
    const h = Math.min(720, Math.max(120, document.documentElement.scrollHeight || document.body.scrollHeight || 220));
    window.parent.postMessage({ jsonrpc: "2.0", frameId: FRAME_ID, method: "ui/resize", params: { height: h } }, "*");
  }
  window.addEventListener("load", function() {
    reportHeight();
    if (typeof ResizeObserver !== "undefined") {
      new ResizeObserver(reportHeight).observe(document.body);
    }
  });
})();
</script>`;

  const baseStyle = `
<style>
  :root { color-scheme: dark; }
  html, body {
    margin: 0;
    padding: 10px;
    background: #0d0f17;
    color: #e4e4e7;
    font-family: Inter, system-ui, -apple-system, sans-serif;
    font-size: 13px;
    box-sizing: border-box;
  }
  *, *::before, *::after { box-sizing: border-box; }
  button, input, select, textarea {
    font-family: inherit;
    color: #f4f4f5;
    background: #181b26;
    border: 1px solid rgba(255,255,255,0.12);
    border-radius: 8px;
    padding: 6px 10px;
  }
  button { cursor: pointer; }
  button:hover { border-color: rgba(129,140,248,0.6); }
</style>`;

  const trimmed = rawHtml.trim();
  if (/<html[\s>]/i.test(trimmed)) {
    if (/<\/head>/i.test(trimmed)) {
      return trimmed.replace(/<\/head>/i, `${baseStyle}${bridgeScript}</head>`);
    }
    return `${baseStyle}${bridgeScript}${trimmed}`;
  }
  return `<!doctype html><html><head><meta charset="utf-8" />${baseStyle}${bridgeScript}</head><body>${trimmed}</body></html>`;
}

export const SandboxedWidgetFrame: React.FC<SandboxedWidgetFrameProps> = ({
  title = "Interactive Widget",
  html,
  serverId,
  resourceUri,
  badge,
  defaultHeight = 260,
  allowPinToStoryboard = true,
  className = "",
}) => {
  const { activeBoardId, storyboards, refreshStudio, pushToast, setSection } = usePulse();
  const [loadedHtml, setLoadedHtml] = useState<string>(html ?? "");
  const [loading, setLoading] = useState<boolean>(!html && Boolean(serverId && resourceUri));
  const [error, setError] = useState<string | null>(null);
  const [collapsed, setCollapsed] = useState(false);
  const [height, setHeight] = useState(defaultHeight);
  const [reloadNonce, setReloadNonce] = useState(0);
  const iframeRef = useRef<HTMLIFrameElement>(null);
  const frameId = useMemo(
    () => `pw-${Math.random().toString(36).slice(2, 10)}`,
    []
  );

  useEffect(() => {
    if (html !== undefined) {
      setLoadedHtml(html);
      setLoading(false);
      setError(null);
      return;
    }
    if (!serverId || !resourceUri) return;
    let cancelled = false;
    setLoading(true);
    setError(null);
    api
      .readMcpResource(serverId, resourceUri)
      .then((res) => {
        if (cancelled) return;
        const obj = res as { contents?: Array<{ text?: string }> } | string;
        let extracted = "";
        if (typeof obj === "string") {
          extracted = obj;
        } else if (Array.isArray(obj?.contents) && obj.contents[0]?.text) {
          extracted = obj.contents[0].text;
        } else {
          extracted = `<pre>${JSON.stringify(res, null, 2)}</pre>`;
        }
        setLoadedHtml(extracted);
      })
      .catch((e) => {
        if (!cancelled) setError(String(e));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [html, serverId, resourceUri, reloadNonce]);

  useEffect(() => {
    const onMessage = async (ev: MessageEvent) => {
      if (ev.source !== iframeRef.current?.contentWindow) return;
      const msg = ev.data as {
        jsonrpc?: string;
        id?: string;
        frameId?: string;
        method?: string;
        params?: Record<string, unknown>;
      };
      if (!msg || msg.jsonrpc !== "2.0" || msg.frameId !== frameId || !msg.method) return;

      const reply = (result?: unknown, errMsg?: string) => {
        if (!msg.id) return;
        iframeRef.current?.contentWindow?.postMessage(
          errMsg
            ? { jsonrpc: "2.0", id: msg.id, frameId, error: { code: -32000, message: errMsg } }
            : { jsonrpc: "2.0", id: msg.id, frameId, result: result ?? { ok: true } },
          "*"
        );
      };

      if (msg.method === "ui/resize") {
        const nextH = Number(msg.params?.height);
        if (Number.isFinite(nextH) && nextH >= 120 && nextH <= 720) {
          setHeight(Math.round(nextH));
        }
        return;
      }
      if (msg.method === "pulse/notify") {
        pushToast(String(msg.params?.message ?? "Widget notification"), "info");
        reply({ ok: true });
        return;
      }
      if (msg.method === "pulse/copy") {
        await api.copyTextToClipboard(String(msg.params?.text ?? ""));
        pushToast("Copied from widget", "success");
        reply({ ok: true });
        return;
      }
      if (msg.method === "tools/call") {
        if (!serverId) {
          reply(undefined, "No MCP server attached to this widget");
          return;
        }
        try {
          const toolName = String(msg.params?.name ?? "");
          const toolArgs = (msg.params?.arguments as Record<string, unknown>) ?? {};
          const res = await api.callMcpTool(serverId, toolName, toolArgs);
          reply(res);
        } catch (e) {
          reply(undefined, String(e));
        }
      }
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, [frameId, pushToast, serverId]);

  const srcDoc = useMemo(
    () => (loadedHtml ? buildWrappedSrcDoc(loadedHtml, frameId) : ""),
    [loadedHtml, frameId]
  );

  const handlePinToStoryboard = async () => {
    const targetBoard = activeBoardId || storyboards[0]?.id;
    if (!targetBoard) {
      pushToast("Create a Storyboard first to pin widgets", "warning");
      return;
    }
    try {
      await api.createStoryboardCard({
        board_id: targetBoard,
        card_type: "widget",
        title,
        width: 420,
        height: Math.max(300, Math.min(540, height + 50)),
        data_json: {
          html: loadedHtml,
          resource_uri: resourceUri ?? null,
          server_id: serverId ?? null,
        },
      });
      await refreshStudio(targetBoard);
      pushToast(`Pinned "${title}" to Storyboard`, "success");
      setSection("storyboard");
    } catch (e) {
      pushToast(`Failed to pin widget: ${String(e)}`, "error");
    }
  };

  return (
    <div
      className={`rounded-xl border overflow-hidden flex flex-col ${className}`}
      style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-strong)" }}
      onPointerDown={(e) => e.stopPropagation()}
    >
      <div
        className="px-2.5 py-1.5 border-b flex items-center justify-between gap-2 text-[11px]"
        style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex items-center gap-1.5 min-w-0">
          <AppWindow className="w-3.5 h-3.5 text-indigo-400 shrink-0" />
          <span className="font-semibold truncate">{title}</span>
          <span
            className="text-[9.5px] font-mono px-1.5 py-0.5 rounded shrink-0"
            style={{ backgroundColor: "var(--accent-soft)", color: "var(--accent-hover)" }}
          >
            {badge ?? (resourceUri ? "MCP UI" : "Sandboxed Widget")}
          </span>
        </div>
        <div className="flex items-center gap-1 shrink-0">
          {allowPinToStoryboard && loadedHtml && (
            <button
              type="button"
              onClick={() => void handlePinToStoryboard()}
              className="flex items-center gap-1 px-2 py-0.5 rounded-md border text-[10px] hover:bg-white/10 cursor-pointer"
              style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
              title="Pin interactive widget onto active Storyboard"
            >
              <Pin className="w-2.5 h-2.5" />
              Pin
            </button>
          )}
          <button
            type="button"
            onClick={() => setReloadNonce((n) => n + 1)}
            className="p-1 rounded hover:bg-white/10 cursor-pointer opacity-70 hover:opacity-100"
            title="Reload widget"
          >
            <RefreshCw className="w-3 h-3" />
          </button>
          <button
            type="button"
            onClick={() => setCollapsed((v) => !v)}
            className="p-1 rounded hover:bg-white/10 cursor-pointer opacity-70 hover:opacity-100"
            title={collapsed ? "Expand widget" : "Collapse widget"}
          >
            {collapsed ? <ChevronDown className="w-3 h-3" /> : <ChevronUp className="w-3 h-3" />}
          </button>
        </div>
      </div>

      {!collapsed && (
        <div className="w-full relative" style={{ height }}>
          {loading ? (
            <div className="h-full flex items-center justify-center text-xs opacity-60 font-mono">
              Loading sandboxed UI resource...
            </div>
          ) : error ? (
            <div className="p-3 text-xs text-rose-400 font-mono">{error}</div>
          ) : (
            <iframe
              key={`${frameId}-${reloadNonce}`}
              ref={iframeRef}
              title={title}
              sandbox="allow-scripts"
              srcDoc={srcDoc}
              className="w-full h-full border-0 block"
            />
          )}
        </div>
      )}
    </div>
  );
};
