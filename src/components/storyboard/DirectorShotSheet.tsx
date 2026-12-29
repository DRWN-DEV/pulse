import React from "react";
import {
  ArrowDown,
  ArrowUp,
  Clapperboard,
  Download,
  ExternalLink,
  Film,
  Image as ImageIcon,
  Music,
  Palette,
  Plus,
  Sparkles,
  Trash2,
} from "lucide-react";
import type { Storyboard, StoryboardCard, VideoAnalysisResult } from "../../types";

interface DirectorShotSheetProps {
  board: Storyboard;
  cards: StoryboardCard[];
  videoAnalysesByHash: Record<string, VideoAnalysisResult>;
  onUpdateCard: (id: string, patch: { title?: string; duration_secs?: number; data_json?: Record<string, unknown> }) => void;
  onShiftOrder: (idx: number, dir: -1 | 1) => void;
  onDeleteCard: (id: string) => void;
  onPopoutCard: (card: StoryboardCard) => void;
  onAnalyzeVideo: (card: StoryboardCard) => void;
  onAddShot: () => void;
  onExportTreatment: () => void;
}

const STATUS_META: Record<string, { label: string; color: string; bg: string }> = {
  idea: { label: "Idea", color: "#94A3B8", bg: "rgba(148,163,184,0.14)" },
  scripted: { label: "Scripted", color: "#818CF8", bg: "rgba(129,140,248,0.16)" },
  filmed: { label: "Filmed", color: "#F59E0B", bg: "rgba(245,158,11,0.16)" },
  edited: { label: "Edited", color: "#22D3EE", bg: "rgba(34,211,238,0.16)" },
  published: { label: "Published", color: "#10B981", bg: "rgba(16,185,129,0.16)" },
};

const SHOT_TYPES = ["Hook Close-Up", "Wide Establishing", "Medium Shot", "Screen Demo", "B-Roll", "POV", "Insert", "End CTA"];
const CAMERA_MOVES = ["Static", "Push-In", "Whip Pan", "Match Cut", "Tracking", "Zoom Reveal", "Smooth Cut", "Handheld"];

export const DirectorShotSheet: React.FC<DirectorShotSheetProps> = ({
  board,
  cards,
  videoAnalysesByHash,
  onUpdateCard,
  onShiftOrder,
  onDeleteCard,
  onPopoutCard,
  onAnalyzeVideo,
  onAddShot,
  onExportTreatment,
}) => {
  const totalDur = cards.reduce((acc, c) => acc + (c.duration_secs || 3), 0);
  const completedCount = cards.filter((c) => {
    const st = String(c.data_json.status ?? "idea").toLowerCase();
    return st === "edited" || st === "published";
  }).length;
  const pct = cards.length ? Math.round((completedCount / cards.length) * 100) : 0;

  let runningTime = 0;

  return (
    <div className="flex-1 min-h-0 flex flex-col overflow-hidden" style={{ backgroundColor: "var(--bg-canvas)" }}>
      {/* Production Bar */}
      <div
        className="px-5 py-3 border-b flex flex-wrap items-center justify-between gap-3 shrink-0"
        style={{ backgroundColor: "var(--bg-rail)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex items-center gap-4">
          <div>
            <div className="text-xs font-semibold flex items-center gap-2">
              <Clapperboard className="w-3.5 h-3.5 text-rose-400" />
              <span>Director&apos;s Shot Sheet · {board.name}</span>
              <span className="font-mono text-[10px] px-1.5 py-0.5 rounded bg-white/10">
                {board.aspect_ratio}
              </span>
            </div>
            <div className="text-[11px] opacity-60 font-mono mt-0.5">
              {cards.length} shots · {totalDur.toFixed(1)}s runtime · {completedCount}/{cards.length} cut-ready ({pct}%)
            </div>
          </div>
          <div className="w-36 h-2 rounded-full bg-white/10 overflow-hidden hidden sm:block">
            <div
              className="h-full rounded-full transition-all duration-300"
              style={{
                width: `${pct}%`,
                background: "linear-gradient(90deg, #6366F1, #10B981)",
              }}
            />
          </div>
        </div>

        <div className="flex items-center gap-2">
          <button
            onClick={onAddShot}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl border text-xs font-medium cursor-pointer hover:bg-white/10"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            <Plus className="w-3.5 h-3.5 text-indigo-400" />
            Add Shot Row
          </button>
          <button
            onClick={onExportTreatment}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-xs font-semibold text-white cursor-pointer hover:brightness-110"
            style={{ backgroundColor: "var(--accent)" }}
          >
            <Download className="w-3.5 h-3.5" />
            Export Treatment (.md)
          </button>
        </div>
      </div>

      {/* Shot Sheet Grid */}
      <div className="flex-1 overflow-auto p-4">
        <div
          className="rounded-2xl border overflow-hidden"
          style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
        >
          <table className="w-full text-left border-collapse text-xs">
            <thead>
              <tr
                className="border-b text-[10px] font-mono uppercase tracking-wider opacity-65"
                style={{ backgroundColor: "var(--bg-rail)", borderColor: "var(--border-subtle)" }}
              >
                <th className="py-2.5 px-3 w-16">Beat</th>
                <th className="py-2.5 px-2 w-20">Frame</th>
                <th className="py-2.5 px-3 min-w-[170px]">Scene Title</th>
                <th className="py-2.5 px-2 w-36">Shot / Camera</th>
                <th className="py-2.5 px-3 min-w-[240px]">Visual Direction &amp; VO / Dialogue</th>
                <th className="py-2.5 px-2 w-24">Dur / TC</th>
                <th className="py-2.5 px-2 w-28">Status</th>
                <th className="py-2.5 px-3 w-28 text-right">Actions</th>
              </tr>
            </thead>
            <tbody>
              {cards.map((card, idx) => {
                const tcStart = runningTime;
                runningTime += card.duration_secs || 3;
                const statusKey = String(card.data_json.status ?? "scripted").toLowerCase();
                const statusMeta = STATUS_META[statusKey] ?? STATUS_META.idea;
                const shotType = String(card.data_json.shotType ?? card.data_json.shot_type ?? "B-Roll");
                const cameraMove = String(card.data_json.cameraMove ?? "Smooth Cut");
                const visual = String(card.data_json.visual ?? card.data_json.body ?? card.data_json.text ?? "");
                const dialogue = String(card.data_json.dialogue ?? "");
                const analysis = card.asset_hash ? videoAnalysesByHash[card.asset_hash] : undefined;

                return (
                  <tr
                    key={card.id}
                    className="border-b hover:bg-white/[0.025] transition-colors align-top"
                    style={{ borderColor: "var(--border-subtle)" }}
                  >
                    <td className="py-2.5 px-3">
                      <div className="flex items-center gap-1">
                        <span className="font-mono font-bold text-indigo-300">
                          #{String(idx + 1).padStart(2, "0")}
                        </span>
                        <div className="flex flex-col">
                          <button
                            disabled={idx === 0}
                            onClick={() => onShiftOrder(idx, -1)}
                            className="p-0.5 opacity-50 hover:opacity-100 disabled:opacity-20 cursor-pointer"
                          >
                            <ArrowUp className="w-3 h-3" />
                          </button>
                          <button
                            disabled={idx === cards.length - 1}
                            onClick={() => onShiftOrder(idx, 1)}
                            className="p-0.5 opacity-50 hover:opacity-100 disabled:opacity-20 cursor-pointer"
                          >
                            <ArrowDown className="w-3 h-3" />
                          </button>
                        </div>
                      </div>
                    </td>

                    <td className="py-2.5 px-2">
                      <div className="w-16 h-12 rounded-lg border overflow-hidden bg-black/50 flex items-center justify-center relative" style={{ borderColor: "var(--border-subtle)" }}>
                        {card.thumb_url || (card.card_type === "image" && card.media_url) ? (
                          <img
                            src={card.thumb_url || card.media_url || ""}
                            alt={card.title}
                            className="w-full h-full object-cover"
                          />
                        ) : card.card_type === "video" ? (
                          <Film className="w-4 h-4 text-pink-400" />
                        ) : card.card_type === "audio" ? (
                          <Music className="w-4 h-4 text-cyan-400" />
                        ) : card.card_type === "palette" ? (
                          <Palette className="w-4 h-4 text-purple-400" />
                        ) : (
                          <ImageIcon className="w-4 h-4 opacity-40" />
                        )}
                        <span className="absolute bottom-0.5 right-0.5 text-[8px] font-mono px-1 rounded bg-black/75 uppercase">
                          {card.card_type}
                        </span>
                      </div>
                    </td>

                    <td className="py-2.5 px-3 space-y-1">
                      <input
                        defaultValue={card.title}
                        onBlur={(e) => {
                          if (e.target.value.trim() && e.target.value !== card.title) {
                            onUpdateCard(card.id, { title: e.target.value.trim() });
                          }
                        }}
                        className="w-full bg-transparent font-medium outline-none border-b border-transparent focus:border-indigo-500/60 pb-0.5"
                      />
                      {analysis && (
                        <button
                          onClick={() => onAnalyzeVideo(card)}
                          className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-pink-500/15 text-pink-300 border border-pink-500/30 text-[9.5px] font-mono cursor-pointer hover:bg-pink-500/25"
                        >
                          <Sparkles className="w-2.5 h-2.5" />
                          Hook {analysis.hook_score}/100 · {analysis.platform_posts.length} posts
                        </button>
                      )}
                    </td>

                    <td className="py-2.5 px-2 space-y-1">
                      <select
                        value={shotType}
                        onChange={(e) =>
                          onUpdateCard(card.id, {
                            data_json: { ...card.data_json, shotType: e.target.value, shot_type: e.target.value },
                          })
                        }
                        className="w-full rounded-md border px-1.5 py-1 text-[11px] bg-transparent outline-none"
                        style={{ borderColor: "var(--border-subtle)" }}
                      >
                        {!SHOT_TYPES.includes(shotType) && (
                          <option value={shotType} className="bg-zinc-900">
                            {shotType}
                          </option>
                        )}
                        {SHOT_TYPES.map((s) => (
                          <option key={s} value={s} className="bg-zinc-900">
                            {s}
                          </option>
                        ))}
                      </select>
                      <select
                        value={cameraMove}
                        onChange={(e) =>
                          onUpdateCard(card.id, {
                            data_json: { ...card.data_json, cameraMove: e.target.value },
                          })
                        }
                        className="w-full rounded-md border px-1.5 py-1 text-[10.5px] opacity-80 bg-transparent outline-none"
                        style={{ borderColor: "var(--border-subtle)" }}
                      >
                        {!CAMERA_MOVES.includes(cameraMove) && (
                          <option value={cameraMove} className="bg-zinc-900">
                            {cameraMove}
                          </option>
                        )}
                        {CAMERA_MOVES.map((m) => (
                          <option key={m} value={m} className="bg-zinc-900">
                            {m}
                          </option>
                        ))}
                      </select>
                    </td>

                    <td className="py-2.5 px-3 space-y-1.5">
                      <textarea
                        rows={2}
                        defaultValue={visual}
                        placeholder="Visual action / framing direction..."
                        onBlur={(e) => {
                          if (e.target.value !== visual) {
                            onUpdateCard(card.id, {
                              data_json: { ...card.data_json, visual: e.target.value },
                            });
                          }
                        }}
                        className="w-full rounded-lg border px-2 py-1 text-[11px] bg-black/20 outline-none resize-none"
                        style={{ borderColor: "var(--border-subtle)" }}
                      />
                      <input
                        defaultValue={dialogue}
                        placeholder="VO / Dialogue / On-screen hook text..."
                        onBlur={(e) => {
                          if (e.target.value !== dialogue) {
                            onUpdateCard(card.id, {
                              data_json: { ...card.data_json, dialogue: e.target.value },
                            });
                          }
                        }}
                        className="w-full rounded-lg border px-2 py-1 text-[11px] italic text-indigo-200/90 bg-indigo-500/5 outline-none"
                        style={{ borderColor: "rgba(99,102,241,0.22)" }}
                      />
                    </td>

                    <td className="py-2.5 px-2 font-mono">
                      <div className="flex items-center gap-1">
                        <input
                          type="number"
                          min={0.5}
                          max={300}
                          step={0.5}
                          defaultValue={card.duration_secs}
                          onBlur={(e) => {
                            const v = Math.max(0.5, Number(e.target.value) || 3);
                            if (v !== card.duration_secs) {
                              onUpdateCard(card.id, { duration_secs: v });
                            }
                          }}
                          className="w-12 rounded border px-1 py-0.5 text-right bg-transparent outline-none"
                          style={{ borderColor: "var(--border-subtle)" }}
                        />
                        <span className="opacity-50">s</span>
                      </div>
                      <div className="text-[10px] opacity-50 mt-1">
                        @{tcStart.toFixed(1)}s
                      </div>
                    </td>

                    <td className="py-2.5 px-2">
                      <select
                        value={statusKey}
                        onChange={(e) =>
                          onUpdateCard(card.id, {
                            data_json: { ...card.data_json, status: e.target.value },
                          })
                        }
                        className="w-full rounded-lg border px-2 py-1 text-[11px] font-medium outline-none cursor-pointer"
                        style={{
                          backgroundColor: statusMeta.bg,
                          borderColor: `${statusMeta.color}55`,
                          color: statusMeta.color,
                        }}
                      >
                        {Object.entries(STATUS_META).map(([k, v]) => (
                          <option key={k} value={k} className="bg-zinc-900 text-white">
                            {v.label}
                          </option>
                        ))}
                      </select>
                    </td>

                    <td className="py-2.5 px-3 text-right">
                      <div className="inline-flex items-center gap-1">
                        {card.card_type === "video" && (
                          <button
                            onClick={() => onAnalyzeVideo(card)}
                            className="p-1.5 rounded-lg bg-pink-500/15 text-pink-300 hover:bg-pink-500/25 cursor-pointer"
                            title="Open AI Video Intelligence Lab"
                          >
                            <Sparkles className="w-3.5 h-3.5" />
                          </button>
                        )}
                        <button
                          onClick={() => onPopoutCard(card)}
                          className="p-1.5 rounded-lg hover:bg-white/10 text-cyan-400 cursor-pointer"
                          title="Pop Out Always-on-Top"
                        >
                          <ExternalLink className="w-3.5 h-3.5" />
                        </button>
                        <button
                          onClick={() => onDeleteCard(card.id)}
                          className="p-1.5 rounded-lg hover:bg-rose-500/20 text-zinc-400 hover:text-rose-400 cursor-pointer"
                          title="Delete shot"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </td>
                  </tr>
                );
              })}
              {cards.length === 0 && (
                <tr>
                  <td colSpan={8} className="py-16 text-center opacity-60">
                    No shots on this board yet. Click &quot;Add Shot Row&quot; or drop media on the Canvas!
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
};
