import React, { useMemo, useState } from "react";
import { Brain, Check, ChevronDown, ChevronRight, Copy } from "lucide-react";
import { api } from "../../lib/tauri";
import { SandboxedWidgetFrame } from "./SandboxedWidgetFrame";

function splitThinkBlocks(raw: string): { thinking: string[]; answer: string; unclosedThink: boolean } {
  const thinking: string[] = [];
  let unclosedThink = false;
  let answer = raw.replace(/<think>([\s\S]*?)<\/think>/gi, (_m, inner: string) => {
    const cleaned = inner.trim();
    if (cleaned) thinking.push(cleaned);
    return "";
  });
  // Handle in-progress or truncated unclosed <think> tags gracefully
  const openIdx = answer.toLowerCase().indexOf("<think>");
  if (openIdx !== -1) {
    unclosedThink = true;
    const inner = answer.slice(openIdx + 7).trim();
    if (inner) thinking.push(inner);
    answer = answer.slice(0, openIdx);
  }
  return { thinking, answer: answer.trim(), unclosedThink };
}

interface MarkdownRendererProps {
  content: string;
  compact?: boolean;
  inverted?: boolean;
}

type Block =
  | { type: "code"; lang: string; code: string }
  | { type: "heading"; level: number; text: string }
  | { type: "hr" }
  | { type: "quote"; lines: string[] }
  | { type: "ul"; items: string[] }
  | { type: "ol"; items: string[] }
  | { type: "table"; headers: string[]; rows: string[][] }
  | { type: "paragraph"; lines: string[] };

function parseMarkdownBlocks(raw: string): Block[] {
  const lines = raw.replace(/\r\n/g, "\n").split("\n");
  const blocks: Block[] = [];
  let i = 0;

  const isTableSep = (line: string) =>
    /^\s*\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)+\|?\s*$/.test(line);

  const splitTableRow = (line: string) =>
    line
      .trim()
      .replace(/^\|/, "")
      .replace(/\|$/, "")
      .split("|")
      .map((c) => c.trim());

  while (i < lines.length) {
    const line = lines[i];

    // Blank line
    if (!line.trim()) {
      i++;
      continue;
    }

    // Fenced code block (``` or ~~~)
    const fenceMatch = line.match(/^\s*(```+|~~~+)\s*([a-zA-Z0-9_+-]*)\s*$/);
    if (fenceMatch) {
      const marker = fenceMatch[1][0];
      const lang = (fenceMatch[2] || "").toLowerCase();
      i++;
      const codeLines: string[] = [];
      while (i < lines.length && !new RegExp(`^\\s*${marker}{3,}\\s*$`).test(lines[i])) {
        codeLines.push(lines[i]);
        i++;
      }
      if (i < lines.length) i++; // consume closing fence
      blocks.push({ type: "code", lang, code: codeLines.join("\n") });
      continue;
    }

    // Horizontal rule
    if (/^\s*(?:---+|___+|\*\*\*+)\s*$/.test(line)) {
      blocks.push({ type: "hr" });
      i++;
      continue;
    }

    // Heading
    const headMatch = line.match(/^\s*(#{1,4})\s+(.+)$/);
    if (headMatch) {
      blocks.push({ type: "heading", level: headMatch[1].length, text: headMatch[2].trim() });
      i++;
      continue;
    }

    // Table
    if (line.includes("|") && i + 1 < lines.length && isTableSep(lines[i + 1])) {
      const headers = splitTableRow(line);
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length && lines[i].trim() && lines[i].includes("|")) {
        rows.push(splitTableRow(lines[i]));
        i++;
      }
      blocks.push({ type: "table", headers, rows });
      continue;
    }

    // Blockquote
    if (/^\s*>\s?/.test(line)) {
      const qLines: string[] = [];
      while (i < lines.length && /^\s*>\s?/.test(lines[i])) {
        qLines.push(lines[i].replace(/^\s*>\s?/, ""));
        i++;
      }
      blocks.push({ type: "quote", lines: qLines });
      continue;
    }

    // Unordered list
    if (/^\s*[-*•]\s+/.test(line)) {
      const items: string[] = [];
      while (i < lines.length && /^\s*[-*•]\s+/.test(lines[i])) {
        items.push(lines[i].replace(/^\s*[-*•]\s+/, ""));
        i++;
      }
      blocks.push({ type: "ul", items });
      continue;
    }

    // Ordered list
    if (/^\s*\d+[.)]\s+/.test(line)) {
      const items: string[] = [];
      while (i < lines.length && /^\s*\d+[.)]\s+/.test(lines[i])) {
        items.push(lines[i].replace(/^\s*\d+[.)]\s+/, ""));
        i++;
      }
      blocks.push({ type: "ol", items });
      continue;
    }

    // Paragraph
    const pLines: string[] = [];
    while (
      i < lines.length &&
      lines[i].trim() &&
      !/^\s*(```+|~~~+|#{1,4}\s|>\s?|[-*•]\s+|\d+[.)]\s+|(?:---+|___+|\*\*\*+)\s*$)/.test(lines[i]) &&
      !(lines[i].includes("|") && i + 1 < lines.length && isTableSep(lines[i + 1]))
    ) {
      pLines.push(lines[i]);
      i++;
    }
    if (pLines.length > 0) {
      blocks.push({ type: "paragraph", lines: pLines });
    } else {
      i++;
    }
  }

  return blocks;
}

function renderInline(text: string, inverted?: boolean): React.ReactNode[] {
  const nodes: React.ReactNode[] = [];
  const tokenRegex =
    /(`[^`\n]+`|\*\*[^*\n]+\*\*|__[^_\n]+__|~~[^~\n]+~~|\*[^*\n]+\*|\[([^\]]+)\]\((https?:\/\/[^\s)]+)\))/g;
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  let key = 0;

  while ((match = tokenRegex.exec(text)) !== null) {
    if (match.index > lastIndex) {
      nodes.push(text.slice(lastIndex, match.index));
    }
    const token = match[0];
    if (token.startsWith("`")) {
      nodes.push(
        <code
          key={key++}
          className="px-1.5 py-0.5 rounded font-mono text-[0.88em]"
          style={{
            backgroundColor: inverted ? "rgba(0,0,0,0.22)" : "var(--code-bg)",
            color: inverted ? "#FFFFFF" : "var(--accent-hover)",
          }}
        >
          {token.slice(1, -1)}
        </code>
      );
    } else if (token.startsWith("**") || token.startsWith("__")) {
      nodes.push(
        <strong key={key++} className="font-semibold">
          {renderInline(token.slice(2, -2), inverted)}
        </strong>
      );
    } else if (token.startsWith("~~")) {
      nodes.push(
        <del key={key++} className="opacity-65">
          {renderInline(token.slice(2, -2), inverted)}
        </del>
      );
    } else if (token.startsWith("*")) {
      nodes.push(
        <em key={key++} className="italic">
          {renderInline(token.slice(1, -1), inverted)}
        </em>
      );
    } else if (token.startsWith("[") && match[2] && match[3]) {
      const label = match[2];
      const href = match[3];
      nodes.push(
        <a
          key={key++}
          href={href}
          target="_blank"
          rel="noopener noreferrer"
          className="underline underline-offset-2 hover:opacity-80"
          style={{ color: inverted ? "#E0E7FF" : "var(--accent-hover)" }}
        >
          {label}
        </a>
      );
    }
    lastIndex = match.index + token.length;
  }

  if (lastIndex < text.length) {
    nodes.push(text.slice(lastIndex));
  }
  return nodes;
}

const CodeBlock: React.FC<{ lang: string; code: string; inverted?: boolean }> = ({
  lang,
  code,
  inverted,
}) => {
  const [copied, setCopied] = useState(false);

  if (lang === "pulse-widget") {
    return (
      <div className="my-2">
        <SandboxedWidgetFrame
          title="Pulse Generative Micro-Tool"
          html={code}
          badge="pulse-widget"
          defaultHeight={240}
        />
      </div>
    );
  }

  return (
    <div
      className="my-2 rounded-xl border overflow-hidden"
      style={{
        backgroundColor: inverted ? "rgba(0,0,0,0.28)" : "var(--code-bg)",
        borderColor: inverted ? "rgba(255,255,255,0.18)" : "var(--border-subtle)",
      }}
    >
      <div
        className="px-2.5 py-1 border-b flex items-center justify-between text-[10px] font-mono"
        style={{
          borderColor: inverted ? "rgba(255,255,255,0.14)" : "var(--border-subtle)",
          color: inverted ? "rgba(255,255,255,0.75)" : "var(--text-muted)",
        }}
      >
        <span>{lang || "code"}</span>
        <button
          type="button"
          onClick={async () => {
            await api.copyTextToClipboard(code);
            setCopied(true);
            window.setTimeout(() => setCopied(false), 1400);
          }}
          className="flex items-center gap-1 hover:opacity-100 opacity-80 cursor-pointer"
        >
          {copied ? <Check className="w-3 h-3 text-emerald-400" /> : <Copy className="w-3 h-3" />}
          {copied ? "Copied" : "Copy"}
        </button>
      </div>
      <pre className="p-2.5 overflow-x-auto text-[11.5px] font-mono leading-relaxed m-0">
        <code>{code}</code>
      </pre>
    </div>
  );
};

export const MarkdownRenderer: React.FC<MarkdownRendererProps> = ({
  content,
  compact = false,
  inverted = false,
}) => {
  const { thinking, answer, unclosedThink } = useMemo(() => splitThinkBlocks(content || ""), [content]);
  const [showThink, setShowThink] = useState(() => thinking.length > 0 && !answer);
  const blocks = useMemo(() => parseMarkdownBlocks(answer), [answer]);

  return (
    <div className={`space-y-2 ${compact ? "text-xs" : "text-[13px]"} leading-relaxed selectable break-words`}>
      {thinking.length > 0 && !inverted && (
        <div
          className="rounded-xl border overflow-hidden"
          style={{
            backgroundColor: "var(--bg-canvas)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <button
            type="button"
            onClick={() => setShowThink((v) => !v)}
            className="w-full flex items-center gap-1.5 px-2.5 py-1.5 text-[11px] font-medium cursor-pointer hover:bg-white/5 transition-colors"
            style={{ color: "var(--text-muted)" }}
          >
            {showThink ? (
              <ChevronDown className="w-3 h-3 shrink-0" />
            ) : (
              <ChevronRight className="w-3 h-3 shrink-0" />
            )}
            <Brain className="w-3 h-3 text-purple-400 shrink-0" />
            <span>{unclosedThink && !answer ? "Deep Thinking..." : "Deep Think Reasoning"}</span>
            <span className="ml-auto font-mono text-[9.5px] opacity-60">
              {showThink ? "Hide" : "Show"}
            </span>
          </button>
          {showThink && (
            <div
              className="px-3 py-2 border-t text-[11px] leading-relaxed whitespace-pre-wrap opacity-80 max-h-60 overflow-y-auto font-mono"
              style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
            >
              {thinking.join("\n\n---\n\n")}
            </div>
          )}
        </div>
      )}
      {blocks.map((b, idx) => {
        switch (b.type) {
          case "heading": {
            const cls =
              b.level === 1
                ? "text-base font-bold pt-1"
                : b.level === 2
                  ? "text-sm font-semibold pt-1"
                  : "text-xs font-semibold uppercase tracking-wide opacity-90 pt-0.5";
            return (
              <div key={idx} className={cls}>
                {renderInline(b.text, inverted)}
              </div>
            );
          }
          case "hr":
            return (
              <hr
                key={idx}
                className="border-0 h-px my-2"
                style={{
                  backgroundColor: inverted ? "rgba(255,255,255,0.22)" : "var(--border-subtle)",
                }}
              />
            );
          case "quote":
            return (
              <blockquote
                key={idx}
                className="pl-3 border-l-2 italic opacity-90 space-y-0.5"
                style={{
                  borderColor: inverted ? "rgba(255,255,255,0.45)" : "var(--accent)",
                }}
              >
                {b.lines.map((ln, i) => (
                  <div key={i}>{renderInline(ln, inverted)}</div>
                ))}
              </blockquote>
            );
          case "ul":
            return (
              <ul key={idx} className="list-disc pl-4 space-y-1">
                {b.items.map((item, i) => (
                  <li key={i}>{renderInline(item, inverted)}</li>
                ))}
              </ul>
            );
          case "ol":
            return (
              <ol key={idx} className="list-decimal pl-4 space-y-1">
                {b.items.map((item, i) => (
                  <li key={i}>{renderInline(item, inverted)}</li>
                ))}
              </ol>
            );
          case "table":
            return (
              <div
                key={idx}
                className="overflow-x-auto rounded-lg border my-1.5"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                <table className="w-full text-left border-collapse text-[11.5px]">
                  <thead>
                    <tr
                      className="border-b"
                      style={{
                        backgroundColor: "var(--bg-surface)",
                        borderColor: "var(--border-subtle)",
                      }}
                    >
                      {b.headers.map((h, i) => (
                        <th key={i} className="px-2.5 py-1.5 font-semibold">
                          {renderInline(h, inverted)}
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {b.rows.map((row, rIdx) => (
                      <tr
                        key={rIdx}
                        className="border-b last:border-b-0"
                        style={{ borderColor: "var(--border-subtle)" }}
                      >
                        {row.map((cell, cIdx) => (
                          <td key={cIdx} className="px-2.5 py-1.5">
                            {renderInline(cell, inverted)}
                          </td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            );
          case "code":
            return <CodeBlock key={idx} lang={b.lang} code={b.code} inverted={inverted} />;
          case "paragraph":
            return (
              <p key={idx} className="m-0">
                {b.lines.map((ln, i) => (
                  <React.Fragment key={i}>
                    {i > 0 && <br />}
                    {renderInline(ln, inverted)}
                  </React.Fragment>
                ))}
              </p>
            );
        }
      })}
    </div>
  );
};
