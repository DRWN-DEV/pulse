import React, { useEffect, useState } from "react";
import { motion } from "motion/react";
import { Ghost, Pin, PinOff, X } from "lucide-react";
import { springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import type { StoryboardCard } from "../../types";
import { StoryboardCardContent } from "../storyboard/StoryboardCardContent";

export const PopoutCardWindow: React.FC<{ cardId: string }> = ({ cardId }) => {
  const [card, setCard] = useState<StoryboardCard | null>(null);
  const [opacity, setOpacity] = useState(1);
  const [pinned, setPinned] = useState(true);
  const [ghost, setGhost] = useState(false);

  const clean = cardId.replace(/[^a-zA-Z0-9_-]/g, "_");
  const windowLabel = `popout-${clean}`;

  const load = async () => {
    const c = await api.getStoryboardCard(cardId);
    setCard(c);
  };

  useEffect(() => {
    void load();
    const unsub = api.onEvent("pulse://storyboard-updated", () => void load());
    return () => {
      void unsub.then((fn) => fn());
    };
  }, [cardId]);

  if (!card) {
    return (
      <div className="h-screen w-screen flex items-center justify-center text-xs bg-zinc-950 text-zinc-400">
        Loading PureRef Pop-Out...
      </div>
    );
  }

  return (
    <motion.div
      initial={{ opacity: 0, scale: 0.96 }}
      animate={{ opacity: 1, scale: 1 }}
      transition={springs.modal}
      className="h-screen w-screen flex flex-col overflow-hidden border aurora-rim"
      style={{
        backgroundColor: "var(--bg-elevated)",
        borderColor: ghost ? "#22D3EE" : "var(--accent-border)",
      }}
    >
      {/* PureRef Ultra-Thin Always-on-Top Chrome */}
      <div
        onMouseDown={(e) => {
          if ((e.target as HTMLElement).closest("button,input")) return;
          if (e.buttons === 1) void api.startDraggingNamedWindow(windowLabel);
        }}
        className="h-8 px-2.5 border-b flex items-center justify-between gap-2 select-none shrink-0 cursor-move"
        style={{ backgroundColor: "var(--bg-rail)", borderColor: "var(--border-subtle)" }}
      >
        <span className="text-[11px] font-semibold truncate">{card.title}</span>

        <div className="flex items-center gap-1.5 shrink-0">
          <input
            type="range"
            min={0.25}
            max={1}
            step={0.05}
            value={opacity}
            onChange={(e) => {
              const v = Number(e.target.value);
              setOpacity(v);
              void api.setPopoutOpacity(windowLabel, v);
            }}
            className="w-16 accent-cyan-400 cursor-pointer"
            title={`Window Opacity: ${Math.round(opacity * 100)}%`}
          />
          <button
            onClick={() => {
              const next = !pinned;
              setPinned(next);
              void api.setPopoutAlwaysOnTop(windowLabel, next);
            }}
            className="p-1 rounded hover:bg-white/10 cursor-pointer"
            style={{ color: pinned ? "#22D3EE" : "var(--text-muted)" }}
            title="Toggle Always-on-Top"
          >
            {pinned ? <Pin className="w-3 h-3" /> : <PinOff className="w-3 h-3" />}
          </button>
          <button
            onClick={() => {
              const next = !ghost;
              setGhost(next);
              void api.setPopoutClickThrough(windowLabel, next);
            }}
            className="p-1 rounded hover:bg-white/10 cursor-pointer"
            style={{ color: ghost ? "#F43F5E" : "var(--text-muted)" }}
            title="Click-Through Ghost Mode (Restore anytime from System Tray -> Restore Click-Through Pop-Outs)"
          >
            <Ghost className="w-3 h-3" />
          </button>
          <button
            onClick={() => void api.closeNamedWindow(windowLabel)}
            className="p-1 rounded hover:bg-rose-500/80 hover:text-white cursor-pointer"
            style={{ color: "var(--text-muted)" }}
            title="Close Pop-Out"
          >
            <X className="w-3 h-3" />
          </button>
        </div>
      </div>

      <StoryboardCardContent
        card={card}
        onPatch={(patch) => {
          void api.updateStoryboardCard({ id: card.id, ...patch }).then(setCard);
        }}
        onCopyText={(t) => void api.copyTextToClipboard(t)}
        onOpenExternal={(u) => void api.openExternal(u)}
      />
    </motion.div>
  );
};
