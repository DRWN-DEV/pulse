import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertTriangle,
  ArrowLeftRight,
  ChevronLeft,
  ChevronRight,
  Clapperboard,
  ClipboardPaste,
  ExternalLink,
  Eye,
  EyeOff,
  FileText,
  Film,
  GanttChart,
  Globe,
  Grid,
  Image as ImageIcon,
  Layers,
  Link2,
  ListChecks,
  Loader2,
  Magnet,
  Maximize2,
  Music,
  Palette,
  Pause,
  Play,
  Plus,
  Shield,
  Sparkles,
  Table2,
  Trash2,
  Workflow,
  X,
  Zap,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { backdropVariants, modalVariants, springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type {
  EdgeAnchor,
  EdgeStyle,
  StoryboardCard,
  VideoAnalysisProgressEvent,
  VideoAnalysisResult,
} from "../../types";
import { HoloSelect, type HoloSelectOption } from "../common/HoloSelect";
import { SynapseMargin } from "../common/SynapseMargin";
import { StoryboardCardContent, type SafeZonePreset } from "./StoryboardCardContent";
import { DirectorShotSheet } from "./DirectorShotSheet";
import { VideoIntelligenceDrawer } from "./VideoIntelligenceDrawer";
import {
  buildConnectorGeometry,
  buildDraftWireGeometry,
  findNearestDropTarget,
  getPortPoint,
  resolveAnchors,
  SIDE_ANCHORS,
  type CardRect,
  type SideAnchor,
} from "./connectorGeometry";

const EDGE_COLORS = ["#6366F1", "#06B6D4", "#10B981", "#F59E0B", "#F43F5E", "#A855F7"];

export const StoryboardView: React.FC = () => {
  const {
    storyboards,
    activeBoardId,
    setActiveBoardId,
    boardCards,
    boardEdges,
    refreshStudio,
    refreshProductivity,
    refreshAutomations,
    setSection,
    pushToast,
    publishFlowThread,
    dismissFlowThread,
  } = usePulse();

  // Big-Studio Director Controls
  const [viewMode, setViewMode] = useState<"canvas" | "sheet" | "timeline">("canvas");
  const [snapToGrid, setSnapToGrid] = useState(true);
  const [safeZone, setSafeZone] = useState<SafeZonePreset>("off");
  const [dragOverMedia, setDragOverMedia] = useState(false);
  const [runningBoard, setRunningBoard] = useState(false);
  const [pulsingEdgeIds, setPulsingEdgeIds] = useState<string[]>([]);

  // AI Video Intelligence Drawer state
  const [videoAnalyses, setVideoAnalyses] = useState<Record<string, VideoAnalysisResult>>({});
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [activeAnalysis, setActiveAnalysis] = useState<VideoAnalysisResult | null>(null);
  const [analyzingVideo, setAnalyzingVideo] = useState(false);
  const [activeVideoCard, setActiveVideoCard] = useState<StoryboardCard | null>(null);
  const [videoProgress, setVideoProgress] = useState<VideoAnalysisProgressEvent | null>(null);

  const [zoom, setZoom] = useState(1);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [panning, setPanning] = useState(false);
  const panStartRef = useRef({ mx: 0, my: 0, px: 0, py: 0 });
  const canvasRef = useRef<HTMLDivElement>(null);

  const [dragCard, setDragCard] = useState<{
    id: string;
    startX: number;
    startY: number;
    origX: number;
    origY: number;
  } | null>(null);
  const [resizeCard, setResizeCard] = useState<{
    id: string;
    startX: number;
    startY: number;
    origW: number;
    origH: number;
  } | null>(null);
  const [localPositions, setLocalPositions] = useState<
    Record<string, { x: number; y: number; width: number; height: number }>
  >({});

  // Interactive Flow Connector State
  const [showConnectors, setShowConnectors] = useState(true);
  const [selectedEdgeId, setSelectedEdgeId] = useState<string | null>(null);
  const [hoveredEdgeId, setHoveredEdgeId] = useState<string | null>(null);
  const [edgeLabelDraft, setEdgeLabelDraft] = useState("");
  const [connecting, setConnecting] = useState<{
    fromCardId: string;
    fromAnchor: SideAnchor;
    currentX: number;
    currentY: number;
  } | null>(null);
  const [hoveredTarget, setHoveredTarget] = useState<{
    cardId: string;
    anchor: EdgeAnchor;
    snappedSide?: SideAnchor;
    rect: CardRect;
  } | null>(null);
  const hoveredTargetRef = useRef(hoveredTarget);
  hoveredTargetRef.current = hoveredTarget;

  const [creatingBoard, setCreatingBoard] = useState(false);
  const [newBoardName, setNewBoardName] = useState("");
  const [newBoardRatio, setNewBoardRatio] = useState<"9:16" | "16:9" | "1:1">("9:16");
  const [deleteModalOpen, setDeleteModalOpen] = useState(false);
  const [confirmDeleteAll, setConfirmDeleteAll] = useState(false);
  const [deletingBoards, setDeletingBoards] = useState(false);

  // Animatic Preview Player state
  const [animaticOpen, setAnimaticOpen] = useState(false);
  const [animaticPlaying, setAnimaticPlaying] = useState(false);
  const [animaticTime, setAnimaticTime] = useState(0);

  const fileInputRef = useRef<HTMLInputElement>(null);

  const activeBoard = storyboards.find((b) => b.id === activeBoardId) ?? storyboards[0] ?? null;

  const boardSelectOptions: HoloSelectOption[] = useMemo(
    () =>
      storyboards.map((b) => ({
        value: b.id,
        label: b.name,
        dotColor: b.aspect_ratio === "9:16" ? "#22D3EE" : b.aspect_ratio === "16:9" ? "#34D399" : "#A78BFA",
        meta: `${b.aspect_ratio} · ${b.card_count}`,
      })),
    [storyboards]
  );

  const handleDeleteCurrentBoard = async () => {
    if (!activeBoard || deletingBoards) return;
    setDeletingBoards(true);
    try {
      const targetId = activeBoard.id;
      const targetName = activeBoard.name;
      const remaining = storyboards.filter((b) => b.id !== targetId);
      await api.deleteStoryboard(targetId);
      const nextId = remaining[0]?.id ?? null;
      setActiveBoardId(nextId);
      await refreshStudio(nextId ?? undefined);
      setDeleteModalOpen(false);
      setConfirmDeleteAll(false);
      pushToast(`Deleted storyboard "${targetName}"`, "info");
    } catch (err) {
      pushToast(`Failed deleting storyboard: ${String(err)}`, "error");
    } finally {
      setDeletingBoards(false);
    }
  };

  const handleClearCurrentBoardCards = async () => {
    if (!activeBoard || deletingBoards) return;
    setDeletingBoards(true);
    try {
      const removed = await api.clearStoryboardCards(activeBoard.id);
      await refreshStudio(activeBoard.id);
      setDeleteModalOpen(false);
      setConfirmDeleteAll(false);
      pushToast(`Cleared ${removed} card${removed === 1 ? "" : "s"} from "${activeBoard.name}"`, "info");
    } catch (err) {
      pushToast(`Failed clearing cards: ${String(err)}`, "error");
    } finally {
      setDeletingBoards(false);
    }
  };

  const handleDeleteAllBoards = async () => {
    if (deletingBoards) return;
    setDeletingBoards(true);
    try {
      const removed = await api.deleteAllStoryboards();
      setActiveBoardId(null);
      await refreshStudio();
      setDeleteModalOpen(false);
      setConfirmDeleteAll(false);
      pushToast(`Deleted all ${removed} storyboard${removed === 1 ? "" : "s"}`, "info");
    } catch (err) {
      pushToast(`Failed deleting all storyboards: ${String(err)}`, "error");
    } finally {
      setDeletingBoards(false);
    }
  };

  // Hydrate persisted AI Video Intelligence analyses
  const refreshVideoAnalyses = useCallback(async () => {
    try {
      const list = await api.listVideoAnalyses(40);
      const map: Record<string, VideoAnalysisResult> = {};
      for (const item of list) {
        map[item.asset_hash] = item;
      }
      setVideoAnalyses(map);
    } catch {
      // non-fatal
    }
  }, []);

  useEffect(() => {
    void refreshVideoAnalyses();
    const unlisten = api.onEvent<VideoAnalysisProgressEvent>(
      "pulse://video-analysis-progress",
      (ev) => {
        setVideoProgress(ev.percent >= 100 ? null : ev);
      }
    );
    return () => {
      void unlisten.then((fn) => fn());
    };
  }, [refreshVideoAnalyses]);

  const handleAnalyzeVideoCard = useCallback(
    async (card: StoryboardCard, goal?: string, platforms?: string[]) => {
      if (!card.asset_hash) {
        pushToast("This card has no video file linked yet.", "warning");
        return;
      }
      setActiveVideoCard(card);
      setDrawerOpen(true);
      const cached = videoAnalyses[card.asset_hash];
      if (cached && !goal) {
        setActiveAnalysis(cached);
        return;
      }
      setAnalyzingVideo(true);
      if (!cached) setActiveAnalysis(null);
      try {
        const res = await api.analyzeVideoAsset({
          pathOrHash: card.asset_hash,
          boardId: activeBoard?.id ?? null,
          cardId: card.id,
          creativeGoal: goal ?? null,
          platforms: platforms ?? null,
          allowCloud: true,
        });
        setActiveAnalysis(res);
        setVideoAnalyses((prev) => ({ ...prev, [res.asset_hash]: res }));
        await refreshStudio(activeBoard?.id);
        pushToast(
          `Video analyzed (${res.vision_mode.replace(/_/g, " ")}) · Hook ${res.hook_score}/100`,
          "success"
        );
      } catch (e) {
        pushToast(`Video analysis failed: ${String(e)}`, "error");
      } finally {
        setAnalyzingVideo(false);
      }
    },
    [activeBoard?.id, pushToast, refreshStudio, videoAnalyses]
  );

  const handleLaunchVideoPipeline = useCallback(
    async (targetHash: string, fileName?: string, cardId?: string) => {
      try {
        pushToast("Running AI Video → Multi-Platform Captions → Taste Review automation...", "info");
        const run = await api.triggerVideoAutomation({
          pathOrHash: targetHash,
          fileName: fileName ?? null,
          boardId: activeBoard?.id ?? null,
          cardId: cardId ?? null,
        });
        await refreshAutomations();
        if (run.status === "waiting_approval") {
          pushToast("Video analyzed! Review & customize your captions before posting.", "success");
        } else if (run.status === "failed") {
          pushToast(`Pipeline failed: ${run.error_message ?? "check Automation logs"}`, "error");
        } else {
          pushToast(`Video pipeline completed (${run.status})!`, "success");
        }
      } catch (e) {
        pushToast(`Automation launch failed: ${String(e)}`, "error");
      }
    },
    [activeBoard?.id, pushToast, refreshAutomations]
  );

  const handleRunExecutableBoard = async () => {
    if (!activeBoard || runningBoard) return;
    setRunningBoard(true);
    try {
      const res = await api.runStoryboardPipeline(activeBoard.id, true);
      if (res.ordered_edge_ids.length > 0) {
        setShowConnectors(true);
        setPulsingEdgeIds(res.ordered_edge_ids);
        window.setTimeout(() => setPulsingEdgeIds([]), 2600);
      }
      await refreshProductivity();
      await refreshStudio();
      pushToast(
        `Executed ${res.steps_executed} storyboard beat(s) → saved Director's Treatment & Launch Caption!`,
        "success",
        () => setSection("drafts"),
        "Open Drafts"
      );
      publishFlowThread({
        label: `Board executed (${res.steps_executed} beats)`,
        actionLabel: "Open Caption Vault →",
        accent: "#EC4899",
        run: () => {
          dismissFlowThread();
          setSection("drafts");
        },
      });
    } catch (e) {
      pushToast(`Board run failed: ${String(e)}`, "error");
    } finally {
      setRunningBoard(false);
    }
  };

  const fitAllToView = useCallback(() => {
    const el = canvasRef.current;
    if (!el || boardCards.length === 0) {
      setPan({ x: 0, y: 0 });
      setZoom(1);
      return;
    }
    const minX = Math.min(...boardCards.map((c) => c.x));
    const minY = Math.min(...boardCards.map((c) => c.y));
    const maxX = Math.max(...boardCards.map((c) => c.x + c.width));
    const maxY = Math.max(...boardCards.map((c) => c.y + c.height));
    const contentW = Math.max(300, maxX - minX + 120);
    const contentH = Math.max(240, maxY - minY + 120);
    const viewW = el.clientWidth;
    const viewH = el.clientHeight;
    const nextZoom = Math.min(1.15, Math.max(0.38, Math.min(viewW / contentW, viewH / contentH)));
    setZoom(+nextZoom.toFixed(2));
    setPan({
      x: Math.round((viewW - (maxX - minX) * nextZoom) / 2 - minX * nextZoom),
      y: Math.round((viewH - (maxY - minY) * nextZoom) / 2 - minY * nextZoom),
    });
  }, [boardCards]);

  const sortedSeq = useMemo(
    () => [...boardCards].sort((a, b) => a.seq_order - b.seq_order),
    [boardCards]
  );

  const seqIndexMap = useMemo(() => {
    const map = new Map<string, number>();
    sortedSeq.forEach((c, idx) => map.set(c.id, idx + 1));
    return map;
  }, [sortedSeq]);

  const cardRectMap = useMemo(() => {
    const map = new Map<string, CardRect>();
    for (const card of boardCards) {
      const loc = localPositions[card.id];
      map.set(card.id, {
        x: loc?.x ?? card.x,
        y: loc?.y ?? card.y,
        width: loc?.width ?? card.width,
        height: loc?.height ?? card.height,
      });
    }
    return map;
  }, [boardCards, localPositions]);

  const selectedEdge = useMemo(
    () => boardEdges.find((e) => e.id === selectedEdgeId) ?? null,
    [boardEdges, selectedEdgeId]
  );

  useEffect(() => {
    setEdgeLabelDraft(selectedEdge?.label ?? "");
  }, [selectedEdge?.id, selectedEdge?.label]);

  // Delete selected connector with Delete / Backspace when not typing in an input
  useEffect(() => {
    if (!selectedEdgeId) return;
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
      if (e.key === "Delete" || e.key === "Backspace") {
        e.preventDefault();
        const id = selectedEdgeId;
        setSelectedEdgeId(null);
        void api.deleteStoryboardEdge(id).then(() => {
          void refreshStudio(activeBoard?.id);
          pushToast("Removed flow connector", "info");
        });
      } else if (e.key === "Escape") {
        setSelectedEdgeId(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [selectedEdgeId, activeBoard?.id, pushToast, refreshStudio]);

  const clientToCanvas = useCallback(
    (clientX: number, clientY: number) => {
      const rect = canvasRef.current?.getBoundingClientRect();
      if (!rect) return { x: 0, y: 0 };
      return {
        x: (clientX - rect.left - pan.x) / zoom,
        y: (clientY - rect.top - pan.y) / zoom,
      };
    },
    [pan.x, pan.y, zoom]
  );

  const startConnectorDrag = (e: React.MouseEvent, cardId: string, anchor: SideAnchor) => {
    e.stopPropagation();
    e.preventDefault();
    const rect = cardRectMap.get(cardId);
    if (!rect) return;
    const { point } = getPortPoint(rect, anchor);
    setSelectedEdgeId(null);
    setShowConnectors(true);
    setConnecting({
      fromCardId: cardId,
      fromAnchor: anchor,
      currentX: point.x,
      currentY: point.y,
    });
  };

  const totalRuntime = useMemo(
    () => sortedSeq.reduce((acc, c) => acc + Math.max(0.5, c.duration_secs || 3), 0),
    [sortedSeq]
  );

  // Timed Animatic Playback Clock
  useEffect(() => {
    if (!animaticOpen || !animaticPlaying) return;
    const id = window.setInterval(() => {
      setAnimaticTime((prev) => {
        const next = prev + 0.05;
        if (next >= totalRuntime) {
          setAnimaticPlaying(false);
          return 0;
        }
        return next;
      });
    }, 50);
    return () => window.clearInterval(id);
  }, [animaticOpen, animaticPlaying, totalRuntime]);

  const currentAnimaticBeat = useMemo(() => {
    let cursor = 0;
    for (let i = 0; i < sortedSeq.length; i++) {
      const d = Math.max(0.5, sortedSeq[i].duration_secs || 3);
      if (animaticTime >= cursor && animaticTime < cursor + d) {
        return { card: sortedSeq[i], idx: i, localTime: animaticTime - cursor, beatDur: d };
      }
      cursor += d;
    }
    return sortedSeq[0]
      ? { card: sortedSeq[0], idx: 0, localTime: 0, beatDur: sortedSeq[0].duration_secs || 3 }
      : null;
  }, [sortedSeq, animaticTime]);

  // Global mouse move/up for silky card drag, resize, pan & drag-to-connect wires
  useEffect(() => {
    if (!dragCard && !resizeCard && !panning && !connecting) return;
    const onMove = (e: MouseEvent) => {
      if (panning) {
        setPan({
          x: panStartRef.current.px + (e.clientX - panStartRef.current.mx),
          y: panStartRef.current.py + (e.clientY - panStartRef.current.my),
        });
      } else if (connecting) {
        const pt = clientToCanvas(e.clientX, e.clientY);
        setConnecting((prev) => (prev ? { ...prev, currentX: pt.x, currentY: pt.y } : null));
        const allCards = boardCards
          .map((c) => {
            const rect = cardRectMap.get(c.id);
            return rect ? { id: c.id, rect } : null;
          })
          .filter((x): x is { id: string; rect: CardRect } => x !== null);
        setHoveredTarget(findNearestDropTarget(pt, connecting.fromCardId, allCards, 30 / zoom));
      } else if (dragCard) {
        const dx = (e.clientX - dragCard.startX) / zoom;
        const dy = (e.clientY - dragCard.startY) / zoom;
        const c = boardCards.find((b) => b.id === dragCard.id);
        const snap = (v: number) => (snapToGrid ? Math.round(v / 24) * 24 : Math.round(v));
        setLocalPositions((prev) => ({
          ...prev,
          [dragCard.id]: {
            x: snap(dragCard.origX + dx),
            y: snap(dragCard.origY + dy),
            width: prev[dragCard.id]?.width ?? c?.width ?? 340,
            height: prev[dragCard.id]?.height ?? c?.height ?? 260,
          },
        }));
      } else if (resizeCard) {
        const dx = (e.clientX - resizeCard.startX) / zoom;
        const dy = (e.clientY - resizeCard.startY) / zoom;
        const c = boardCards.find((b) => b.id === resizeCard.id);
        setLocalPositions((prev) => ({
          ...prev,
          [resizeCard.id]: {
            x: prev[resizeCard.id]?.x ?? c?.x ?? 40,
            y: prev[resizeCard.id]?.y ?? c?.y ?? 40,
            width: Math.max(240, Math.round(resizeCard.origW + dx)),
            height: Math.max(180, Math.round(resizeCard.origH + dy)),
          },
        }));
      }
    };
    const onUp = () => {
      if (connecting) {
        const target = hoveredTargetRef.current;
        if (target && activeBoard && target.cardId !== connecting.fromCardId) {
          void api
            .createStoryboardEdge({
              board_id: activeBoard.id,
              from_card_id: connecting.fromCardId,
              to_card_id: target.cardId,
              from_anchor: connecting.fromAnchor,
              to_anchor: target.anchor,
              style: "animated",
              color: "#6366F1",
            })
            .then((edge) => {
              setSelectedEdgeId(edge.id);
              void refreshStudio(activeBoard.id);
              pushToast("Connected storyboard flow", "success");
            })
            .catch((err) => pushToast(String(err), "error"));
        }
        setConnecting(null);
        setHoveredTarget(null);
      }
      if (dragCard) {
        const pos = localPositions[dragCard.id];
        if (pos) void api.updateStoryboardCard({ id: dragCard.id, x: pos.x, y: pos.y });
        setDragCard(null);
      }
      if (resizeCard) {
        const pos = localPositions[resizeCard.id];
        if (pos)
          void api.updateStoryboardCard({
            id: resizeCard.id,
            width: pos.width,
            height: pos.height,
          });
        setResizeCard(null);
      }
      if (panning) setPanning(false);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    return () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
  }, [
    dragCard,
    resizeCard,
    panning,
    connecting,
    zoom,
    snapToGrid,
    boardCards,
    localPositions,
    cardRectMap,
    clientToCanvas,
    activeBoard,
    refreshStudio,
    pushToast,
  ]);

  const ingestFile = async (file: File) => {
    if (!activeBoard) return;
    try {
      setVideoProgress(
        file.type.startsWith("video/")
          ? { stage: "uploading", percent: 5, detail: `Streaming "${file.name}" into Asset Vault...`, asset_hash: "" }
          : null
      );
      const asset = await api.uploadAssetFile(file);
      const cardType =
        asset.media_kind === "video"
          ? "video"
          : asset.media_kind === "audio"
            ? "audio"
            : "image";
      const card = await api.createStoryboardCard({
        board_id: activeBoard.id,
        card_type: cardType,
        title: file.name,
        width: cardType === "audio" ? 330 : cardType === "video" ? 420 : 380,
        height: cardType === "audio" ? 190 : cardType === "video" ? 375 : 320,
        asset_hash: asset.hash,
        duration_secs: asset.duration_secs ?? 4.0,
      });
      await refreshStudio(activeBoard.id);
      pushToast(`Stored "${file.name}" in SHA-256 Asset Vault`, "success");
      if (cardType === "video") {
        void handleAnalyzeVideoCard(card);
      }
    } catch (e) {
      setVideoProgress(null);
      pushToast(`Media ingest failed: ${String(e)}`, "error");
    }
  };

  const addQuickCard = async (type: StoryboardCard["card_type"]) => {
    if (!activeBoard) return;
    const defaults: Record<string, { title: string; w: number; h: number; data: Record<string, unknown> }> = {
      script: {
        title: `Scene ${String(boardCards.length + 1).padStart(2, "0")} — New Shot`,
        w: 330,
        h: 245,
        data: { scene: String(boardCards.length + 1).padStart(2, "0"), shot_type: "B-Roll", visual: "", dialogue: "", status: "drafting" },
      },
      palette: {
        title: "Color Swatch Board",
        w: 320,
        h: 225,
        data: { swatches: ["#09090B", "#6366F1", "#22D3EE", "#F43F5E", "#10B981", "#F59E0B"] },
      },
      web: {
        title: "Live Web Reference",
        w: 420,
        h: 340,
        data: { url: "https://example.com" },
      },
      note: {
        title: "Reference Note",
        w: 300,
        h: 210,
        data: { body: "" },
      },
    };
    const d = defaults[type] || defaults.note;
    await api.createStoryboardCard({
      board_id: activeBoard.id,
      card_type: type,
      title: d.title,
      width: d.w,
      height: d.h,
      data_json: d.data,
      duration_secs: 3.0,
    });
    await refreshStudio(activeBoard.id);
  };

  const autoArrangeGrid = async () => {
    if (!activeBoard) return;
    const res = await api.autoLayoutStoryboard(activeBoard.id, true);
    setLocalPositions({});
    setPan({ x: 0, y: 0 });
    await refreshStudio(activeBoard.id);
    pushToast(
      res.edges_created > 0
        ? `Arranged ${res.cards_arranged} cards cleanly & wired ${res.edges_created} flow connector(s)`
        : `Arranged ${res.cards_arranged} cards with zero-overlap connector lanes`,
      "success"
    );
  };

  const shiftSequence = async (idx: number, dir: -1 | 1) => {
    const nextIdx = idx + dir;
    if (nextIdx < 0 || nextIdx >= sortedSeq.length) return;
    const ids = sortedSeq.map((c) => c.id);
    [ids[idx], ids[nextIdx]] = [ids[nextIdx], ids[idx]];
    await api.reorderStoryboardSequence(ids);
    await refreshStudio(activeBoard?.id);
  };

  const fmtRuntime = (s: number) => {
    const m = Math.floor(s / 60);
    const sec = (s % 60).toFixed(1).padStart(4, "0");
    return `${String(m).padStart(2, "0")}:${sec}`;
  };

  return (
    <div className="h-full flex flex-col overflow-hidden">
      {/* Studio Top Toolbar */}
      <div
        className="px-4 py-2.5 border-b flex flex-wrap items-center justify-between gap-2 shrink-0"
        style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex items-center gap-2 flex-wrap">
          <Layers className="w-4 h-4 shrink-0" style={{ color: "var(--accent)" }} />
          {storyboards.length > 0 ? (
            <HoloSelect
              value={activeBoard?.id || ""}
              options={boardSelectOptions}
              onChange={(val) => setActiveBoardId(val)}
              size="sm"
              menuMinWidth={240}
              accentBorder
              className="max-w-[230px] rounded-lg"
              title="Switch active Storyboard"
              ariaLabel="Switch active Storyboard"
            />
          ) : (
            <span className="text-xs font-medium px-2 py-1 rounded-lg border opacity-70" style={{ borderColor: "var(--border-subtle)" }}>
              No Storyboards
            </span>
          )}
          <button
            type="button"
            onClick={() => setCreatingBoard(!creatingBoard)}
            className="h-7 px-2 rounded-lg border hover:bg-white/5 cursor-pointer flex items-center gap-1 text-[11px] font-medium"
            style={{ borderColor: "var(--border-subtle)" }}
            title="Create new Storyboard"
          >
            <Plus className="w-3.5 h-3.5 text-cyan-400" />
            <span className="hidden sm:inline">New</span>
          </button>
          {storyboards.length > 0 && (
            <button
              type="button"
              onClick={() => {
                setConfirmDeleteAll(false);
                setDeleteModalOpen(true);
              }}
              className="h-7 px-2 rounded-lg border hover:bg-rose-500/15 hover:border-rose-500/40 hover:text-rose-300 cursor-pointer flex items-center gap-1 text-[11px] font-medium transition-colors"
              style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
              title="Delete current storyboard, clear cards, or delete all storyboards"
            >
              <Trash2 className="w-3.5 h-3.5" />
              <span className="hidden sm:inline">Delete</span>
            </button>
          )}

          {/* Big-Studio View Mode Switcher: Canvas | Shot Sheet | Beat Timeline */}
          <div
            className="flex items-center p-0.5 rounded-lg border ml-1"
            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
          >
            {(
              [
                { id: "canvas", label: "Canvas", icon: <Layers className="w-3 h-3" /> },
                { id: "sheet", label: "Shot Sheet", icon: <Table2 className="w-3 h-3" /> },
                { id: "timeline", label: "Timeline", icon: <GanttChart className="w-3 h-3" /> },
              ] as const
            ).map((mode) => {
              const active = viewMode === mode.id;
              return (
                <button
                  key={mode.id}
                  onClick={() => setViewMode(mode.id)}
                  className="flex items-center gap-1 px-2 py-1 rounded-md text-[10.5px] font-medium cursor-pointer transition-colors"
                  style={{
                    backgroundColor: active ? "var(--accent-soft)" : "transparent",
                    color: active ? "var(--accent-hover)" : "var(--text-muted)",
                  }}
                >
                  {mode.icon}
                  {mode.label}
                </button>
              );
            })}
          </div>
        </div>

        {/* Add Floating Card Controls */}
        <div className="flex flex-wrap items-center gap-1">
          <input
            ref={fileInputRef}
            type="file"
            accept="image/*,video/*,audio/*"
            multiple
            className="hidden"
            onChange={(e) => {
              const files = Array.from(e.target.files || []);
              files.forEach((f) => void ingestFile(f));
              e.target.value = "";
            }}
          />
          <button
            onClick={() => fileInputRef.current?.click()}
            className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg border text-[11px] font-medium cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-primary)" }}
            title="Import Image, Video, or Audio into SHA-256 Asset Vault"
          >
            <ImageIcon className="w-3.5 h-3.5 text-cyan-400" />
            + Media
          </button>
          <button
            onClick={async () => {
              try {
                await api.ingestClipboardImageToBoard(activeBoard?.id, "Pasted Reference");
                await refreshStudio(activeBoard?.id);
                pushToast("Pasted Windows clipboard screenshot straight onto board!", "success");
              } catch (err) {
                pushToast(String(err), "warning");
              }
            }}
            className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg border text-[11px] font-medium cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
            title="Paste image from Windows Clipboard"
          >
            <ClipboardPaste className="w-3.5 h-3.5 text-amber-400" />
            Paste Img
          </button>
          <button
            onClick={() => void addQuickCard("script")}
            className="flex items-center gap-1 px-2 py-1.5 rounded-lg border text-[11px] cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)" }}
            title="Add Shot / Script Card"
          >
            <Clapperboard className="w-3.5 h-3.5 text-rose-400" /> Shot
          </button>
          <button
            onClick={() => void addQuickCard("palette")}
            className="flex items-center gap-1 px-2 py-1.5 rounded-lg border text-[11px] cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)" }}
            title="Add Color Palette + Eyedropper Card"
          >
            <Palette className="w-3.5 h-3.5 text-purple-400" /> Palette
          </button>
          <button
            onClick={() => void addQuickCard("web")}
            className="flex items-center gap-1 px-2 py-1.5 rounded-lg border text-[11px] cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)" }}
            title="Add Live Web Embed Window"
          >
            <Globe className="w-3.5 h-3.5 text-emerald-400" /> Web
          </button>
          <button
            onClick={() => void addQuickCard("note")}
            className="flex items-center gap-1 px-2 py-1.5 rounded-lg border text-[11px] cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)" }}
            title="Add Reference Note"
          >
            <FileText className="w-3.5 h-3.5 text-indigo-400" /> Note
          </button>
        </div>

        {/* Right: Connectors, Arrange, Zoom, Sync-to-Tasks, Animatic Preview */}
        <div className="flex items-center gap-1.5">
          <button
            onClick={async () => {
              if (!activeBoard || sortedSeq.length < 2) {
                pushToast("Add at least 2 cards to auto-chain sequence flow", "info");
                return;
              }
              await api.autoConnectStoryboardSequence(activeBoard.id);
              setShowConnectors(true);
              await refreshStudio(activeBoard.id);
              pushToast("Chained flow connectors in sequence order!", "success");
            }}
            className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg border text-[11px] font-medium cursor-pointer hover:bg-indigo-500/15 hover:text-indigo-300 transition-colors"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
            title="Auto-connect all windows in Sequence Strip order (#1 → #2 → #3)"
          >
            <Workflow className="w-3.5 h-3.5 text-indigo-400" />
            Chain Flow
          </button>
          <button
            onClick={() => setShowConnectors((v) => !v)}
            className="flex items-center gap-1 px-2 py-1.5 rounded-lg border text-[11px] font-medium cursor-pointer transition-colors"
            style={{
              backgroundColor: showConnectors ? "var(--accent-soft)" : "transparent",
              borderColor: showConnectors ? "var(--accent-border)" : "var(--border-subtle)",
              color: showConnectors ? "var(--accent-hover)" : "var(--text-muted)",
            }}
            title={showConnectors ? "Hide flow connectors" : "Show flow connectors"}
          >
            {showConnectors ? <Eye className="w-3.5 h-3.5" /> : <EyeOff className="w-3.5 h-3.5" />}
            <span className="font-mono text-[10px]">{boardEdges.length}</span>
          </button>
          {/* Social Platform Safe-Zone Guide Selector */}
          <div
            className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[10.5px]"
            style={{
              backgroundColor: safeZone !== "off" ? "rgba(244,63,94,0.14)" : "transparent",
              borderColor: safeZone !== "off" ? "rgba(244,63,94,0.45)" : "var(--border-subtle)",
              color: safeZone !== "off" ? "#FDA4AF" : "var(--text-muted)",
            }}
            title="Overlay TikTok / Reels / YouTube Safe-Zone UI guides on video & image cards"
          >
            <Shield className="w-3 h-3 shrink-0" />
            <select
              value={safeZone}
              onChange={(e) => setSafeZone(e.target.value as SafeZonePreset)}
              className="bg-transparent outline-none cursor-pointer text-[10.5px]"
            >
              <option value="off" className="bg-zinc-900">Safe Zone: Off</option>
              <option value="tiktok" className="bg-zinc-900">TikTok 9:16</option>
              <option value="reels" className="bg-zinc-900">IG Reels 9:16</option>
              <option value="youtube" className="bg-zinc-900">YouTube 16:9</option>
            </select>
          </div>

          <button
            onClick={() => setSnapToGrid((v) => !v)}
            className="p-1.5 rounded-lg border hover:bg-white/5 cursor-pointer"
            style={{
              backgroundColor: snapToGrid ? "var(--accent-soft)" : "transparent",
              borderColor: snapToGrid ? "var(--accent-border)" : "var(--border-subtle)",
              color: snapToGrid ? "var(--accent-hover)" : "var(--text-muted)",
            }}
            title={snapToGrid ? "Snap-to-Grid 24px ON" : "Snap-to-Grid OFF"}
          >
            <Magnet className="w-3.5 h-3.5" />
          </button>
          <button
            onClick={() => fitAllToView()}
            className="p-1.5 rounded-lg border hover:bg-white/5 cursor-pointer"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-muted)" }}
            title="Fit all cards to viewport"
          >
            <Maximize2 className="w-3.5 h-3.5" />
          </button>
          <button
            onClick={() => void autoArrangeGrid()}
            className="p-1.5 rounded-lg border hover:bg-white/5 cursor-pointer"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-muted)" }}
            title="Auto-arrange grid"
          >
            <Grid className="w-3.5 h-3.5" />
          </button>
          <button
            onClick={() => setZoom((z) => Math.max(0.35, +(z - 0.15).toFixed(2)))}
            className="p-1.5 rounded-lg border hover:bg-white/5 cursor-pointer"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-muted)" }}
          >
            <ZoomOut className="w-3.5 h-3.5" />
          </button>
          <span className="font-mono text-[10.5px] w-10 text-center opacity-70">
            {Math.round(zoom * 100)}%
          </span>
          <button
            onClick={() => setZoom((z) => Math.min(2, +(z + 0.15).toFixed(2)))}
            className="p-1.5 rounded-lg border hover:bg-white/5 cursor-pointer"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-muted)" }}
          >
            <ZoomIn className="w-3.5 h-3.5" />
          </button>

          <button
            disabled={runningBoard}
            onClick={() => void handleRunExecutableBoard()}
            className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg border text-[11px] font-semibold cursor-pointer hover:bg-cyan-500/15 text-cyan-300 disabled:opacity-50"
            style={{ borderColor: "rgba(34,211,238,0.4)" }}
            title="Execute connected Storyboard arrows in topological order → generate Director's Treatment & Launch Caption"
          >
            {runningBoard ? (
              <Loader2 className="w-3.5 h-3.5 animate-spin" />
            ) : (
              <Zap className="w-3.5 h-3.5" />
            )}
            Run Board
          </button>

          <button
            onClick={async () => {
              if (!activeBoard) return;
              const created = await api.syncStoryboardToTasks(activeBoard.id, "today");
              await refreshProductivity();
              pushToast(
                created.length > 0
                  ? `Synced ${created.length} storyboard beat(s) into Today tasks!`
                  : "All cards on this board are already synced to tasks.",
                "success",
                created.length > 0 ? () => setSection("today") : undefined,
                created.length > 0 ? "Open Today" : undefined
              );
              if (created.length > 0) {
                publishFlowThread({
                  label: `${created.length} beat(s) synced to Today`,
                  actionLabel: "Open Today →",
                  accent: "#10B981",
                  run: () => {
                    dismissFlowThread();
                    setSection("today");
                  },
                });
              }
            }}
            className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg border text-[11px] font-medium cursor-pointer hover:bg-emerald-500/15 hover:text-emerald-400"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
            title="Convert storyboard scenes into linked tasks"
          >
            <ListChecks className="w-3.5 h-3.5 text-emerald-400" />
            Sync → Tasks
          </button>

          <button
            onClick={() => {
              setDrawerOpen((v) => !v);
            }}
            className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg border text-[11px] font-semibold cursor-pointer hover:bg-pink-500/15"
            style={{
              backgroundColor: drawerOpen ? "rgba(236,72,153,0.18)" : "transparent",
              borderColor: drawerOpen ? "rgba(236,72,153,0.5)" : "var(--border-subtle)",
              color: drawerOpen ? "#F9A8D4" : "var(--text-secondary)",
            }}
            title="Open AI Video Intelligence Lab"
          >
            <Sparkles className="w-3.5 h-3.5 text-pink-400" />
            AI Video Lab
          </button>

          <button
            onClick={() => {
              setAnimaticTime(0);
              setAnimaticPlaying(true);
              setAnimaticOpen(true);
            }}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-[11px] font-semibold text-white cursor-pointer shadow-sm"
            style={{ background: "linear-gradient(135deg, var(--accent), #EC4899)" }}
          >
            <Play className="w-3 h-3" />
            Animatic ({fmtRuntime(totalRuntime)})
          </button>
        </div>
      </div>

      {/* Inline Create Board Bar */}
      <AnimatePresence initial={false}>
        {creatingBoard && (
          <motion.form
            key="create-board-form"
            initial={{ opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: "auto" }}
            exit={{ opacity: 0, height: 0 }}
            transition={springs.layout}
            onSubmit={async (e) => {
              e.preventDefault();
              if (!newBoardName.trim()) return;
              const b = await api.createStoryboard(newBoardName.trim(), "", newBoardRatio);
              await refreshStudio(b.id);
              setNewBoardName("");
              setCreatingBoard(false);
              pushToast(`Created storyboard "${b.name}"`, "success");
            }}
            className="px-4 py-2 border-b flex items-center gap-2 text-xs overflow-hidden"
            style={{ backgroundColor: "var(--bg-elevated)", borderColor: "var(--accent-border)" }}
          >
            <input
              autoFocus
              value={newBoardName}
              onChange={(e) => setNewBoardName(e.target.value)}
              placeholder="New Storyboard name (e.g., Q2 Product Trailer)..."
              className="flex-1 rounded-lg border px-2.5 py-1.5 outline-none"
              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
            />
            <select
              value={newBoardRatio}
              onChange={(e) => setNewBoardRatio(e.target.value as "9:16" | "16:9" | "1:1")}
              className="rounded-lg border px-2 py-1.5 font-mono"
              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
            >
              <option value="9:16">9:16 Vertical</option>
              <option value="16:9">16:9 Widescreen</option>
              <option value="1:1">1:1 Square</option>
            </select>
            <button type="submit" className="px-3 py-1.5 rounded-lg text-white font-semibold cursor-pointer" style={{ backgroundColor: "var(--accent)" }}>
              Create
            </button>
            <button type="button" onClick={() => setCreatingBoard(false)} className="px-2 opacity-60 cursor-pointer">
              Cancel
            </button>
          </motion.form>
        )}
      </AnimatePresence>

      {/* Studio Main Stage: Canvas | Director's Shot Sheet | NLE Beat Timeline + AI Video Lab Drawer */}
      <div className="flex-1 flex min-h-0 overflow-hidden">
      {!activeBoard ? (
        <div className="flex-1 flex flex-col items-center justify-center p-8 text-center gap-4">
          <div className="w-14 h-14 rounded-2xl flex items-center justify-center bg-cyan-500/12 border border-cyan-500/30 text-cyan-400">
            <Layers className="w-7 h-7" />
          </div>
          <div className="space-y-1 max-w-md">
            <h2 className="text-base font-bold">No Storyboards Yet</h2>
            <p className="text-xs opacity-70">
              Create a fresh 9:16, 16:9, or 1:1 studio canvas to drop media, plan shots, wire flow arrows, and analyze videos.
            </p>
          </div>
          <button
            type="button"
            onClick={() => setCreatingBoard(true)}
            className="holo-cta px-4 py-2 rounded-xl text-xs font-bold flex items-center gap-1.5 cursor-pointer"
          >
            <Plus className="w-4 h-4" />
            Create New Storyboard
          </button>
        </div>
      ) : viewMode === "sheet" && activeBoard ? (
        <DirectorShotSheet
          board={activeBoard}
          cards={sortedSeq}
          videoAnalysesByHash={videoAnalyses}
          onUpdateCard={(id, patch) => {
            void api.updateStoryboardCard({ id, ...patch }).then(() => refreshStudio(activeBoard.id));
          }}
          onShiftOrder={(idx, dir) => void shiftSequence(idx, dir)}
          onDeleteCard={(id) => {
            void api.deleteStoryboardCard(id).then(() => refreshStudio(activeBoard.id));
          }}
          onPopoutCard={(c) => {
            void api
              .openPopoutCard(c.id)
              .then(() => pushToast(`Popped out "${c.title}" Always-on-Top`, "success"))
              .catch((e) => pushToast(String(e), "error"));
          }}
          onAnalyzeVideo={(c) => void handleAnalyzeVideoCard(c)}
          onAddShot={() => void addQuickCard("script")}
          onExportTreatment={() => void handleRunExecutableBoard()}
        />
      ) : viewMode === "timeline" && activeBoard ? (
        <div
          className="flex-1 min-h-0 flex flex-col overflow-hidden p-5 gap-4"
          style={{ backgroundColor: "var(--bg-canvas)" }}
        >
          <div className="flex items-center justify-between">
            <div>
              <div className="text-sm font-semibold flex items-center gap-2">
                <GanttChart className="w-4 h-4 text-cyan-400" />
                Pro NLE Beat Timeline · {activeBoard.name}
              </div>
              <div className="text-xs font-mono opacity-60">
                Total Cut: {fmtRuntime(totalRuntime)} · {sortedSeq.length} proportional tracks
              </div>
            </div>
            <button
              onClick={() => {
                setAnimaticTime(0);
                setAnimaticPlaying(true);
                setAnimaticOpen(true);
              }}
              className="px-3.5 py-1.5 rounded-xl text-xs font-semibold text-white flex items-center gap-1.5 cursor-pointer"
              style={{ background: "linear-gradient(135deg, var(--accent), #EC4899)" }}
            >
              <Play className="w-3.5 h-3.5" />
              Play Animatic Cut
            </button>
          </div>

          <div
            className="flex-1 rounded-2xl border p-4 overflow-auto space-y-4"
            style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
          >
            {/* Track V1: Visual / Video / Shot Blocks */}
            <div className="space-y-1.5">
              <div className="text-[10px] font-mono uppercase tracking-wider text-indigo-300">
                V1 · Visual &amp; Video Cuts
              </div>
              <div className="flex items-stretch gap-1.5 min-h-[86px]">
                {sortedSeq
                  .filter((c) => c.card_type !== "audio")
                  .map((c, idx) => {
                    const widthPx = Math.max(110, Math.round((c.duration_secs || 3) * 34));
                    const va = c.asset_hash ? videoAnalyses[c.asset_hash] : undefined;
                    return (
                      <div
                        key={c.id}
                        style={{
                          width: widthPx,
                          backgroundColor:
                            c.card_type === "video"
                              ? "rgba(236,72,153,0.16)"
                              : "rgba(99,102,241,0.16)",
                          borderColor:
                            c.card_type === "video"
                              ? "rgba(236,72,153,0.5)"
                              : "rgba(99,102,241,0.45)",
                        }}
                        className="shrink-0 rounded-xl border p-2.5 flex flex-col justify-between"
                      >
                        <div className="flex items-center justify-between gap-1 text-[10px] font-mono">
                          <span className="font-bold">#{idx + 1}</span>
                          <span className="opacity-70">{c.duration_secs.toFixed(1)}s</span>
                        </div>
                        <div className="text-xs font-semibold truncate">{c.title}</div>
                        <div className="flex items-center justify-between text-[9.5px] opacity-75">
                          <span className="uppercase">{c.card_type}</span>
                          {va && (
                            <button
                              onClick={() => void handleAnalyzeVideoCard(c)}
                              className="text-pink-300 underline cursor-pointer"
                            >
                              Hook {va.hook_score}
                            </button>
                          )}
                        </div>
                      </div>
                    );
                  })}
              </div>
            </div>

            {/* Track VO: Dialogue / Script On-Screen Hooks */}
            <div className="space-y-1.5">
              <div className="text-[10px] font-mono uppercase tracking-wider text-emerald-300">
                T1 · Dialogue / VO / Hook Captions
              </div>
              <div className="flex items-stretch gap-1.5 min-h-[60px]">
                {sortedSeq
                  .filter((c) => c.card_type !== "audio")
                  .map((c) => {
                    const widthPx = Math.max(110, Math.round((c.duration_secs || 3) * 34));
                    const vo = String(c.data_json.dialogue ?? "");
                    return (
                      <div
                        key={`vo-${c.id}`}
                        style={{
                          width: widthPx,
                          backgroundColor: vo ? "rgba(16,185,129,0.13)" : "rgba(255,255,255,0.03)",
                          borderColor: vo ? "rgba(16,185,129,0.4)" : "var(--border-subtle)",
                        }}
                        className="shrink-0 rounded-xl border px-2.5 py-2 text-[11px] italic flex items-center"
                      >
                        <span className="line-clamp-2 opacity-85">{vo || "— (No VO/Hook text)"}</span>
                      </div>
                    );
                  })}
              </div>
            </div>

            {/* Track A1: Audio / Voiceover Clips */}
            <div className="space-y-1.5">
              <div className="text-[10px] font-mono uppercase tracking-wider text-cyan-300">
                A1 · Audio &amp; Voiceover Clips
              </div>
              <div className="flex items-stretch gap-1.5 min-h-[54px]">
                {sortedSeq.filter((c) => c.card_type === "audio").length > 0 ? (
                  sortedSeq
                    .filter((c) => c.card_type === "audio")
                    .map((c) => (
                      <div
                        key={`aud-${c.id}`}
                        style={{
                          width: Math.max(160, Math.round((c.duration_secs || 4) * 34)),
                          backgroundColor: "rgba(34,211,238,0.14)",
                          borderColor: "rgba(34,211,238,0.45)",
                        }}
                        className="shrink-0 rounded-xl border px-3 py-2 flex items-center justify-between text-xs"
                      >
                        <span className="truncate font-medium flex items-center gap-1.5">
                          <Music className="w-3.5 h-3.5 text-cyan-400" />
                          {c.title}
                        </span>
                        <span className="font-mono text-[10px] opacity-75">
                          {c.duration_secs.toFixed(1)}s
                        </span>
                      </div>
                    ))
                ) : (
                  <div className="text-[11px] opacity-50 py-3">
                    Drop an MP3/WAV voiceover onto the Canvas to populate Track A1.
                  </div>
                )}
              </div>
            </div>
          </div>
        </div>
      ) : (
      <div
        ref={canvasRef}
        className="flex-1 relative overflow-hidden select-none"
        style={{
          backgroundColor: "var(--bg-canvas)",
          backgroundImage:
            "radial-gradient(rgba(148,163,184,0.18) 1px, transparent 1px)",
          backgroundSize: `${24 * zoom}px ${24 * zoom}px`,
          backgroundPosition: `${pan.x}px ${pan.y}px`,
          cursor: connecting ? "crosshair" : panning ? "grabbing" : "grab",
        }}
        onWheel={(e) => {
          if (e.ctrlKey || e.metaKey) {
            e.preventDefault();
            setZoom((z) => Math.min(2, Math.max(0.35, +(z - e.deltaY * 0.001).toFixed(2))));
          }
        }}
        onMouseDown={(e) => {
          if (e.target === e.currentTarget) {
            setSelectedEdgeId(null);
            setPanning(true);
            panStartRef.current = { mx: e.clientX, my: e.clientY, px: pan.x, py: pan.y };
          }
        }}
        onDragEnter={(e) => {
          e.preventDefault();
          setDragOverMedia(true);
        }}
        onDragOver={(e) => {
          e.preventDefault();
          if (!dragOverMedia) setDragOverMedia(true);
        }}
        onDragLeave={(e) => {
          if (e.currentTarget === e.target) setDragOverMedia(false);
        }}
        onDrop={(e) => {
          e.preventDefault();
          setDragOverMedia(false);
          const files = Array.from(e.dataTransfer.files || []);
          files.forEach((f) => void ingestFile(f));
          const clipText = e.dataTransfer.getData("application/pulse-clip");
          if (clipText && activeBoard) {
            try {
              const clip = JSON.parse(clipText) as { kind: string; content: string; asset_hash?: string };
              void api
                .createStoryboardCard({
                  board_id: activeBoard.id,
                  card_type: clip.kind === "image" ? "image" : clip.kind === "hex" ? "palette" : "note",
                  title: clip.kind === "image" ? "Clipboard Image" : "Clipboard Snippet",
                  asset_hash: clip.asset_hash ?? null,
                  data_json:
                    clip.kind === "hex"
                      ? { swatches: [clip.content] }
                      : { body: clip.content },
                })
                .then(() => refreshStudio(activeBoard.id));
            } catch {
              // ignore
            }
          }
        }}
      >
        <div
          style={{
            transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`,
            transformOrigin: "0 0",
            position: "absolute",
            inset: 0,
            pointerEvents: "none",
          }}
        >
          {/* Layer 1: Persistent Directional Bézier Flow Connectors (behind cards so text stays clear) */}
          {showConnectors && boardEdges.length > 0 && (
            <svg
              style={{
                position: "absolute",
                left: 0,
                top: 0,
                width: 1,
                height: 1,
                overflow: "visible",
                zIndex: 1,
                pointerEvents: "none",
              }}
            >
              {boardEdges.map((edge) => {
                const fromRect = cardRectMap.get(edge.from_card_id);
                const toRect = cardRectMap.get(edge.to_card_id);
                if (!fromRect || !toRect) return null;
                const geom = buildConnectorGeometry(
                  fromRect,
                  toRect,
                  edge.from_anchor,
                  edge.to_anchor
                );
                const isSelected = selectedEdgeId === edge.id;
                const isHovered = hoveredEdgeId === edge.id;
                const isPulsing = pulsingEdgeIds.includes(edge.id);
                const active = isSelected || isHovered || isPulsing;
                const strokeW = isPulsing ? 4 : isSelected ? 3 : isHovered ? 2.6 : 2.1;
                const edgeStroke = isPulsing ? "#22D3EE" : edge.color;

                return (
                  <g key={edge.id}>
                    {/* Soft glow halo */}
                    <path
                      d={geom.path}
                      fill="none"
                      stroke={edgeStroke}
                      strokeWidth={isPulsing ? 12 : active ? 9 : 6}
                      strokeOpacity={isPulsing ? 0.45 : isSelected ? 0.28 : isHovered ? 0.2 : 0.1}
                      strokeLinecap="round"
                    />
                    {/* Main directional Bézier path */}
                    <path
                      d={geom.path}
                      fill="none"
                      stroke={edgeStroke}
                      strokeWidth={strokeW}
                      strokeOpacity={active ? 1 : 0.85}
                      strokeLinecap="round"
                      strokeDasharray={edge.style === "dashed" ? "7 6" : undefined}
                      className={edge.style === "animated" || isPulsing ? "storyboard-edge-flow" : undefined}
                    />
                    {/* Start port anchor dot */}
                    <circle
                      cx={geom.start.x}
                      cy={geom.start.y}
                      r={active ? 4.5 : 3.5}
                      fill={edge.color}
                      stroke="var(--bg-canvas)"
                      strokeWidth={1.5}
                    />
                    {/* Crisp directional arrowhead at destination */}
                    <polygon points={geom.arrowPoints} fill={edge.color} />
                    {/* Wide invisible click/hover hit strip */}
                    <path
                      d={geom.path}
                      fill="none"
                      stroke="transparent"
                      strokeWidth={18}
                      style={{ pointerEvents: "stroke", cursor: "pointer" }}
                      onMouseEnter={() => setHoveredEdgeId(edge.id)}
                      onMouseLeave={() => setHoveredEdgeId((prev) => (prev === edge.id ? null : prev))}
                      onMouseDown={(e) => {
                        e.stopPropagation();
                        setSelectedEdgeId(edge.id);
                      }}
                    />
                  </g>
                );
              })}
            </svg>
          )}

          {/* Layer 2: Floating Storyboard Window Cards + Magnetic Node Ports */}
          {boardCards.map((card) => {
            const loc = localPositions[card.id];
            const x = loc?.x ?? card.x;
            const y = loc?.y ?? card.y;
            const width = loc?.width ?? card.width;
            const height = loc?.height ?? card.height;
            const beatNumber = seqIndexMap.get(card.id) ?? 1;
            const isConnectSource = connecting?.fromCardId === card.id;
            const isConnectTarget = hoveredTarget?.cardId === card.id;
            const isTargetCandidate = connecting !== null && !isConnectSource;

            return (
              <motion.div
                key={card.id}
                initial={{ opacity: 0, scale: 0.95 }}
                animate={{ opacity: 1, scale: 1 }}
                transition={springs.modal}
                style={{
                  position: "absolute",
                  left: x,
                  top: y,
                  width,
                  height,
                  zIndex: card.z_index + 10,
                  pointerEvents: "auto",
                }}
                className="group overflow-visible"
              >
                {/* Magnetic Connector Ports on all 4 sides */}
                {SIDE_ANCHORS.map((side) => {
                  const posClass =
                    side === "top"
                      ? "-top-[7px] left-1/2 -translate-x-1/2"
                      : side === "right"
                        ? "-right-[7px] top-1/2 -translate-y-1/2"
                        : side === "bottom"
                          ? "-bottom-[7px] left-1/2 -translate-x-1/2"
                          : "-left-[7px] top-1/2 -translate-y-1/2";
                  const isSnappedPort =
                    isConnectTarget && hoveredTarget?.snappedSide === side;
                  const isActiveOrigin =
                    isConnectSource && connecting?.fromAnchor === side;

                  return (
                    <button
                      key={side}
                      type="button"
                      onMouseDown={(e) => startConnectorDrag(e, card.id, side)}
                      title={`Drag from ${side} port to connect flow to another window`}
                      className={`absolute ${posClass} w-3.5 h-3.5 rounded-full border-2 z-40 cursor-crosshair transition-all duration-150 ${
                        isSnappedPort || isActiveOrigin
                          ? "opacity-100 scale-125"
                          : isTargetCandidate
                            ? "opacity-95 scale-110"
                            : "opacity-35 group-hover:opacity-100 hover:scale-125"
                      }`}
                      style={{
                        backgroundColor:
                          isSnappedPort || isActiveOrigin
                            ? "#22D3EE"
                            : isTargetCandidate
                              ? "var(--accent)"
                              : "var(--bg-elevated)",
                        borderColor:
                          isSnappedPort || isActiveOrigin
                            ? "#FFFFFF"
                            : "var(--accent)",
                        boxShadow:
                          isSnappedPort || isActiveOrigin
                            ? "0 0 12px rgba(34,211,238,0.85)"
                            : isTargetCandidate
                              ? "0 0 8px var(--accent-glow)"
                              : undefined,
                      }}
                    />
                  );
                })}

                {/* Card Chrome & Body */}
                <div
                  className="w-full h-full rounded-2xl border flex flex-col overflow-hidden transition-shadow duration-150"
                  style={{
                    backgroundColor: "var(--bg-elevated)",
                    borderColor: isConnectTarget
                      ? "#22D3EE"
                      : isConnectSource
                        ? "var(--accent)"
                        : "var(--border-strong)",
                    boxShadow: isConnectTarget
                      ? "0 0 0 2px rgba(34,211,238,0.45), var(--shadow-elevated)"
                      : "var(--shadow-elevated)",
                  }}
                >
                  {/* Draggable Card Titlebar */}
                  <div
                    onMouseDown={(e) => {
                      if ((e.target as HTMLElement).closest("button,input")) return;
                      e.stopPropagation();
                      setSelectedEdgeId(null);
                      setDragCard({ id: card.id, startX: e.clientX, startY: e.clientY, origX: x, origY: y });
                    }}
                    className="h-8 px-2.5 border-b flex items-center justify-between gap-2 cursor-move shrink-0"
                    style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                  >
                    <div className="flex items-center gap-1.5 min-w-0">
                      <span
                        className="font-mono text-[9.5px] font-bold px-1.5 py-0.2 rounded shrink-0"
                        style={{
                          backgroundColor: "var(--accent-soft)",
                          color: "var(--accent-hover)",
                        }}
                        title={`Sequence Beat #${beatNumber}`}
                      >
                        #{beatNumber}
                      </span>
                      <span className="font-mono text-[9.5px] px-1.5 py-0.2 rounded bg-white/10 uppercase opacity-75 shrink-0">
                        {card.card_type}
                      </span>
                      <input
                        defaultValue={card.title}
                        onBlur={(e) => {
                          if (e.target.value.trim() && e.target.value !== card.title) {
                            void api.updateStoryboardCard({ id: card.id, title: e.target.value.trim() });
                          }
                        }}
                        className="bg-transparent text-xs font-medium truncate outline-none w-full"
                      />
                    </div>
                    <div className="flex items-center gap-0.5 shrink-0">
                      <button
                        onClick={async () => {
                          try {
                            await api.openPopoutCard(card.id);
                            pushToast(`Popped out "${card.title}" Always-on-Top (PureRef mode)`, "success");
                          } catch (e) {
                            pushToast(String(e), "error");
                          }
                        }}
                        className="p-1 rounded hover:bg-indigo-500/20 text-cyan-400 cursor-pointer"
                        title="Pop Out as Always-on-Top OS Floating Window (PureRef Style)"
                      >
                        <ExternalLink className="w-3 h-3" />
                      </button>
                      <button
                        onClick={async () => {
                          await api.deleteStoryboardCard(card.id);
                          await refreshStudio(activeBoard?.id);
                        }}
                        className="p-1 rounded hover:bg-rose-500/20 text-zinc-400 hover:text-rose-400 cursor-pointer"
                        title="Delete card"
                      >
                        <Trash2 className="w-3 h-3" />
                      </button>
                    </div>
                  </div>

                  {/* Rich Floating Window Body */}
                  <StoryboardCardContent
                    card={card}
                    safeZone={safeZone}
                    videoAnalysis={card.asset_hash ? videoAnalyses[card.asset_hash] : undefined}
                    onAnalyzeVideo={
                      card.card_type === "video"
                        ? (c) => void handleAnalyzeVideoCard(c)
                        : undefined
                    }
                    onLaunchVideoPipeline={
                      card.card_type === "video" && card.asset_hash
                        ? (c) =>
                            void handleLaunchVideoPipeline(
                              c.asset_hash!,
                              c.title,
                              c.id
                            )
                        : undefined
                    }
                    onPatch={(patch) => {
                      void api
                        .updateStoryboardCard({ id: card.id, ...patch })
                        .then(() => refreshStudio(activeBoard?.id));
                    }}
                    onCopyText={(txt) => {
                      void api.copyTextToClipboard(txt);
                      pushToast(`Copied ${txt}`, "success");
                    }}
                    onOpenExternal={(u) => void api.openExternal(u)}
                  />

                  {/* Bottom-Right Resize Grip */}
                  <div
                    onMouseDown={(e) => {
                      e.stopPropagation();
                      setResizeCard({
                        id: card.id,
                        startX: e.clientX,
                        startY: e.clientY,
                        origW: width,
                        origH: height,
                      });
                    }}
                    className="absolute bottom-0 right-0 w-4 h-4 cursor-nwse-resize z-30"
                    style={{
                      background:
                        "linear-gradient(135deg, transparent 50%, rgba(148,163,184,0.45) 50%)",
                    }}
                  />
                </div>
              </motion.div>
            );
          })}

          {/* Layer 3: Clickable Midpoint Label Pills (always crisp & clickable above cards) */}
          {showConnectors &&
            boardEdges.map((edge) => {
              const fromRect = cardRectMap.get(edge.from_card_id);
              const toRect = cardRectMap.get(edge.to_card_id);
              if (!fromRect || !toRect) return null;
              const geom = buildConnectorGeometry(
                fromRect,
                toRect,
                edge.from_anchor,
                edge.to_anchor
              );
              const isSelected = selectedEdgeId === edge.id;
              const isHovered = hoveredEdgeId === edge.id;
              if (!edge.label && !isSelected && !isHovered) return null;

              return (
                <button
                  key={`label-${edge.id}`}
                  type="button"
                  onMouseEnter={() => setHoveredEdgeId(edge.id)}
                  onMouseLeave={() => setHoveredEdgeId((prev) => (prev === edge.id ? null : prev))}
                  onMouseDown={(e) => {
                    e.stopPropagation();
                    setSelectedEdgeId(edge.id);
                  }}
                  style={{
                    position: "absolute",
                    left: geom.mid.x,
                    top: geom.mid.y,
                    transform: "translate(-50%, -50%)",
                    zIndex: 500,
                    pointerEvents: "auto",
                    backgroundColor: "var(--bg-elevated)",
                    borderColor: isSelected ? edge.color : `${edge.color}70`,
                    color: "var(--text-primary)",
                    boxShadow: isSelected
                      ? `0 0 0 2px ${edge.color}40, 0 6px 18px rgba(0,0,0,0.45)`
                      : "0 4px 12px rgba(0,0,0,0.35)",
                  }}
                  className="px-2 py-0.5 rounded-full border text-[10.5px] font-medium flex items-center gap-1.5 whitespace-nowrap cursor-pointer transition-transform hover:scale-105"
                  title="Click to edit connector label, style, color, or delete"
                >
                  <span
                    className="w-1.5 h-1.5 rounded-full shrink-0"
                    style={{ backgroundColor: edge.color }}
                  />
                  <span>{edge.label || "Edit flow"}</span>
                </button>
              );
            })}

          {/* Layer 4: Live Drag-to-Connect Rubber-Band Wire (above everything) */}
          {connecting &&
            (() => {
              const fromRect = cardRectMap.get(connecting.fromCardId);
              if (!fromRect) return null;
              const snappedSide = hoveredTarget
                ? hoveredTarget.snappedSide ??
                  resolveAnchors(fromRect, hoveredTarget.rect, connecting.fromAnchor, "auto").toSide
                : undefined;
              const draft = buildDraftWireGeometry(
                fromRect,
                connecting.fromAnchor,
                { x: connecting.currentX, y: connecting.currentY },
                hoveredTarget && snappedSide
                  ? { rect: hoveredTarget.rect, side: snappedSide }
                  : null
              );
              const wireColor = hoveredTarget ? "#22D3EE" : "#818CF8";

              return (
                <svg
                  style={{
                    position: "absolute",
                    left: 0,
                    top: 0,
                    width: 1,
                    height: 1,
                    overflow: "visible",
                    zIndex: 900,
                    pointerEvents: "none",
                  }}
                >
                  <path
                    d={draft.path}
                    fill="none"
                    stroke={wireColor}
                    strokeWidth={8}
                    strokeOpacity={0.22}
                    strokeLinecap="round"
                  />
                  <path
                    d={draft.path}
                    fill="none"
                    stroke={wireColor}
                    strokeWidth={2.5}
                    strokeLinecap="round"
                    className="storyboard-edge-flow"
                  />
                  <circle cx={draft.start.x} cy={draft.start.y} r={4.5} fill={wireColor} />
                  <polygon points={draft.arrowPoints} fill={wireColor} />
                </svg>
              );
            })()}
        </div>

        {/* Helpful Canvas Hint when cards exist but zero edges are wired */}
        {boardCards.length >= 2 && boardEdges.length === 0 && !connecting && (
          <div
            className="absolute top-3 right-3 px-3 py-1.5 rounded-full border text-[11px] flex items-center gap-1.5 backdrop-blur-md pointer-events-none"
            style={{
              backgroundColor: "rgba(15, 17, 23, 0.78)",
              borderColor: "var(--border-subtle)",
              color: "var(--text-secondary)",
            }}
          >
            <Link2 className="w-3.5 h-3.5 text-indigo-400" />
            <span>Drag any dot on a window edge to wire flow, or click Chain Flow</span>
          </div>
        )}

        {/* Floating Connector Inspector HUD */}
        <AnimatePresence>
          {selectedEdge && (
            <motion.div
              key="edge-inspector"
              initial={{ opacity: 0, y: 12, scale: 0.96 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: 10, scale: 0.96 }}
              transition={springs.modal}
              onMouseDown={(e) => e.stopPropagation()}
              className="absolute bottom-3 left-1/2 -translate-x-1/2 z-50 px-3 py-2 rounded-2xl border flex flex-wrap items-center gap-2.5 shadow-2xl backdrop-blur-xl"
              style={{
                backgroundColor: "var(--bg-elevated)",
                borderColor: "var(--border-strong)",
              }}
            >
              <span className="text-[11px] font-mono opacity-75 max-w-[180px] truncate">
                #{seqIndexMap.get(selectedEdge.from_card_id) ?? "?"} → #
                {seqIndexMap.get(selectedEdge.to_card_id) ?? "?"}
              </span>

              <input
                value={edgeLabelDraft}
                onChange={(e) => setEdgeLabelDraft(e.target.value)}
                onBlur={() => {
                  if (edgeLabelDraft !== selectedEdge.label) {
                    void api
                      .updateStoryboardEdge({ id: selectedEdge.id, label: edgeLabelDraft.trim() })
                      .then(() => refreshStudio(activeBoard?.id));
                  }
                }}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    e.currentTarget.blur();
                  }
                }}
                placeholder="Label (e.g., Match Cut, B-Roll)..."
                className="w-44 rounded-lg border px-2.5 py-1 text-xs outline-none"
                style={{
                  backgroundColor: "var(--bg-canvas)",
                  borderColor: "var(--border-subtle)",
                }}
              />

              {/* Color Swatches */}
              <div className="flex items-center gap-1">
                {EDGE_COLORS.map((c) => (
                  <button
                    key={c}
                    type="button"
                    onClick={() => {
                      void api
                        .updateStoryboardEdge({ id: selectedEdge.id, color: c })
                        .then(() => refreshStudio(activeBoard?.id));
                    }}
                    className="w-4 h-4 rounded-full cursor-pointer transition-transform hover:scale-115"
                    style={{
                      backgroundColor: c,
                      outline: selectedEdge.color === c ? `2px solid ${c}` : "none",
                      outlineOffset: 2,
                    }}
                    title={`Color ${c}`}
                  />
                ))}
              </div>

              {/* Line Style Switcher */}
              <div
                className="flex items-center rounded-lg border p-0.5 text-[10.5px]"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
              >
                {(
                  [
                    { id: "animated", label: "Flow" },
                    { id: "solid", label: "Solid" },
                    { id: "dashed", label: "Dash" },
                  ] as { id: EdgeStyle; label: string }[]
                ).map((st) => (
                  <button
                    key={st.id}
                    type="button"
                    onClick={() => {
                      void api
                        .updateStoryboardEdge({ id: selectedEdge.id, style: st.id })
                        .then(() => refreshStudio(activeBoard?.id));
                    }}
                    className="px-2 py-0.5 rounded-md font-medium cursor-pointer transition-colors"
                    style={{
                      backgroundColor:
                        selectedEdge.style === st.id ? "var(--accent-soft)" : "transparent",
                      color:
                        selectedEdge.style === st.id
                          ? "var(--accent-hover)"
                          : "var(--text-muted)",
                    }}
                  >
                    {st.label}
                  </button>
                ))}
              </div>

              {/* Flip Direction */}
              <button
                type="button"
                onClick={() => {
                  void api
                    .updateStoryboardEdge({
                      id: selectedEdge.id,
                      from_card_id: selectedEdge.to_card_id,
                      to_card_id: selectedEdge.from_card_id,
                      from_anchor: selectedEdge.to_anchor,
                      to_anchor: selectedEdge.from_anchor,
                    })
                    .then(() => refreshStudio(activeBoard?.id));
                }}
                className="p-1.5 rounded-lg border hover:bg-white/10 cursor-pointer"
                style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                title="Reverse connector direction"
              >
                <ArrowLeftRight className="w-3.5 h-3.5" />
              </button>

              {/* Delete Connector */}
              <button
                type="button"
                onClick={async () => {
                  const id = selectedEdge.id;
                  setSelectedEdgeId(null);
                  await api.deleteStoryboardEdge(id);
                  await refreshStudio(activeBoard?.id);
                  pushToast("Deleted flow connector", "info");
                }}
                className="p-1.5 rounded-lg hover:bg-rose-500/20 text-rose-400 cursor-pointer"
                title="Delete connector (Del)"
              >
                <Trash2 className="w-3.5 h-3.5" />
              </button>

              <button
                type="button"
                onClick={() => setSelectedEdgeId(null)}
                className="p-1 rounded-lg opacity-60 hover:opacity-100 cursor-pointer"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </motion.div>
          )}
        </AnimatePresence>

        {boardCards.length === 0 && (
          <div className="absolute inset-0 flex flex-col items-center justify-center pointer-events-none text-xs gap-2 opacity-60">
            <Film className="w-9 h-9 opacity-40" />
            <span>Drop MP4/MOV/WebM videos for instant AI Keyframe &amp; Social Caption Analysis, or add Shots above</span>
          </div>
        )}

        {/* Cinematic Drop Zone Overlay */}
        {dragOverMedia && (
          <div
            className="absolute inset-4 z-50 rounded-3xl border-2 border-dashed flex flex-col items-center justify-center gap-2 pointer-events-none backdrop-blur-sm"
            style={{
              borderColor: "#EC4899",
              backgroundColor: "rgba(236,72,153,0.12)",
            }}
          >
            <Sparkles className="w-8 h-8 text-pink-400" />
            <div className="text-sm font-semibold text-pink-200">
              Drop Video, Image, or Audio onto Studio Board
            </div>
            <div className="text-xs opacity-75">
              Videos automatically extract keyframes, film palette &amp; launch AI Video Intelligence
            </div>
          </div>
        )}

        {/* Interactive Canvas Minimap */}
        {boardCards.length > 0 && (
          <div
            onMouseDown={(e) => e.stopPropagation()}
            onClick={() => fitAllToView()}
            className="absolute bottom-3 right-3 z-30 w-40 h-24 rounded-xl border p-1.5 backdrop-blur-md cursor-pointer hover:border-indigo-400/60 transition-colors"
            style={{
              backgroundColor: "rgba(9,9,11,0.78)",
              borderColor: "var(--border-subtle)",
            }}
            title="Canvas Minimap — click to fit all cards"
          >
            <div className="text-[8.5px] font-mono uppercase opacity-55 mb-1 flex justify-between">
              <span>Minimap</span>
              <span>{boardCards.length} nodes</span>
            </div>
            <div className="relative w-full h-16 overflow-hidden">
              {(() => {
                const minX = Math.min(...boardCards.map((c) => c.x), 0);
                const minY = Math.min(...boardCards.map((c) => c.y), 0);
                const maxX = Math.max(...boardCards.map((c) => c.x + c.width), 1000);
                const maxY = Math.max(...boardCards.map((c) => c.y + c.height), 600);
                const spanX = Math.max(400, maxX - minX);
                const spanY = Math.max(300, maxY - minY);
                return boardCards.map((c) => (
                  <div
                    key={`mm-${c.id}`}
                    style={{
                      position: "absolute",
                      left: `${((c.x - minX) / spanX) * 100}%`,
                      top: `${((c.y - minY) / spanY) * 100}%`,
                      width: `${Math.max(8, (c.width / spanX) * 100)}%`,
                      height: `${Math.max(10, (c.height / spanY) * 100)}%`,
                      backgroundColor:
                        c.card_type === "video"
                          ? "#EC4899"
                          : c.card_type === "palette"
                            ? "#A855F7"
                            : "#6366F1",
                    }}
                    className="rounded-[2px] opacity-80"
                  />
                ));
              })()}
            </div>
          </div>
        )}
      </div>
      )}

      {/* Slide-Over AI Video Intelligence Lab */}
      <AnimatePresence>
        {drawerOpen && (
          <VideoIntelligenceDrawer
            analysis={activeAnalysis}
            analyzing={analyzingVideo}
            progress={videoProgress}
            boardId={activeBoard?.id ?? null}
            onClose={() => setDrawerOpen(false)}
            onReanalyze={async (goal, plats) => {
              if (activeVideoCard) {
                await handleAnalyzeVideoCard(activeVideoCard, goal, plats);
              } else if (activeAnalysis) {
                setAnalyzingVideo(true);
                try {
                  const res = await api.analyzeVideoAsset({
                    pathOrHash: activeAnalysis.asset_hash,
                    boardId: activeBoard?.id ?? null,
                    creativeGoal: goal,
                    platforms: plats,
                    allowCloud: true,
                  });
                  setActiveAnalysis(res);
                  setVideoAnalyses((prev) => ({ ...prev, [res.asset_hash]: res }));
                  pushToast(`Re-analyzed video (${res.hook_score}/100)`, "success");
                } finally {
                  setAnalyzingVideo(false);
                }
              }
            }}
            onSpawnBeats={async (hash) => {
              if (!activeBoard) return;
              const created = await api.spawnVideoBeatsToBoard(hash, activeBoard.id);
              await refreshStudio(activeBoard.id);
              setViewMode("canvas");
              setShowConnectors(true);
              pushToast(
                `Spawned ${created.length} color palette & auto-wired keyframe beats onto Storyboard!`,
                "success"
              );
            }}
            onLaunchSocialPipeline={async (va) => {
              await handleLaunchVideoPipeline(va.asset_hash, va.file_name, va.card_id ?? undefined);
              setSection("automations");
            }}
            onCopyText={(txt) => {
              void api.copyTextToClipboard(txt);
              pushToast("Copied to clipboard", "success");
            }}
            onToast={pushToast}
          />
        )}
      </AnimatePresence>

      <SynapseMargin
        defaultOpen={false}
        query={`${activeBoard?.name ?? ""} ${activeBoard?.description ?? ""} ${boardCards
          .slice(0, 6)
          .map((c) => c.title)
          .join(" ")}`}
        onInsert={(snippet) => {
          if (!activeBoard) return;
          void api
            .createStoryboardCard({
              board_id: activeBoard.id,
              card_type: "note",
              title: "Recalled Memory",
              data_json: { body: snippet },
            })
            .then(() => refreshStudio(activeBoard.id));
          pushToast("Pinned recalled memory onto Storyboard", "success");
        }}
      />
      </div>

      {/* Bottom Sequence Strip & Runtime Calculator */}
      <div
        className="h-24 shrink-0 border-t px-3 py-2 flex items-center gap-3 overflow-x-auto"
        style={{ backgroundColor: "var(--bg-rail)", borderColor: "var(--border-subtle)" }}
      >
        <div className="w-28 shrink-0 flex flex-col justify-between h-full py-0.5 pr-2 border-r" style={{ borderColor: "var(--border-subtle)" }}>
          <div className="text-[10px] font-semibold uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
            Sequence Strip
          </div>
          <div className="font-mono text-sm font-bold text-cyan-400">
            {fmtRuntime(totalRuntime)}
          </div>
          <div className="text-[10px] font-mono opacity-60">{sortedSeq.length} beats</div>
        </div>

        <div className="flex items-center gap-2 flex-1 overflow-x-auto h-full">
          {sortedSeq.map((c, idx) => (
            <div
              key={c.id}
              className="w-40 h-full shrink-0 rounded-xl border p-2 flex flex-col justify-between"
              style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
            >
              <div className="flex items-center justify-between gap-1 text-[10.5px]">
                <span className="font-mono font-bold opacity-60">#{idx + 1}</span>
                <span className="truncate flex-1 font-medium">{c.title}</span>
                {c.card_type === "audio" && <Music className="w-3 h-3 text-cyan-400 shrink-0" />}
              </div>
              <div className="flex items-center justify-between gap-1">
                <div className="flex items-center gap-0.5">
                  <button
                    onClick={() => void shiftSequence(idx, -1)}
                    className="p-0.5 rounded hover:bg-white/10 cursor-pointer opacity-60 hover:opacity-100"
                    disabled={idx === 0}
                  >
                    <ChevronLeft className="w-3 h-3" />
                  </button>
                  <button
                    onClick={() => void shiftSequence(idx, 1)}
                    className="p-0.5 rounded hover:bg-white/10 cursor-pointer opacity-60 hover:opacity-100"
                    disabled={idx === sortedSeq.length - 1}
                  >
                    <ChevronRight className="w-3 h-3" />
                  </button>
                </div>
                <div className="flex items-center gap-1 font-mono text-[10px]">
                  <input
                    type="number"
                    min={0.5}
                    max={120}
                    step={0.5}
                    defaultValue={c.duration_secs}
                    onBlur={(e) => {
                      const v = Math.max(0.5, Number(e.target.value) || 3);
                      if (v !== c.duration_secs) {
                        void api
                          .updateStoryboardCard({ id: c.id, duration_secs: v })
                          .then(() => refreshStudio(activeBoard?.id));
                      }
                    }}
                    className="w-11 text-right rounded border px-1 py-0.2 bg-transparent outline-none"
                    style={{ borderColor: "var(--border-subtle)" }}
                  />
                  <span className="opacity-60">s</span>
                </div>
              </div>
            </div>
          ))}
        </div>
      </div>

      {/* Fullscreen Timed Animatic Preview Modal */}
      <AnimatePresence>
        {animaticOpen && (
          <motion.div
            key="animatic-backdrop"
            variants={backdropVariants}
            initial="initial"
            animate="animate"
            exit="exit"
            className="fixed inset-0 z-50 flex items-center justify-center p-6"
            style={{ backgroundColor: "rgba(0,0,0,0.82)", backdropFilter: "blur(12px)" }}
            onClick={() => {
              setAnimaticPlaying(false);
              setAnimaticOpen(false);
            }}
          >
            <motion.div
              key="animatic-dialog"
              variants={modalVariants}
              initial="initial"
              animate="animate"
              exit="exit"
              className="w-full max-w-4xl h-[78vh] rounded-3xl border flex flex-col overflow-hidden aurora-rim"
              style={{ backgroundColor: "var(--bg-elevated)", borderColor: "var(--accent-border)" }}
              onClick={(e) => e.stopPropagation()}
            >
              <div className="px-5 py-3 border-b flex items-center justify-between" style={{ borderColor: "var(--border-subtle)" }}>
                <div className="flex items-center gap-2">
                  <Film className="w-4 h-4 text-rose-400" />
                  <span className="text-sm font-semibold">{activeBoard?.name} — Timed Animatic</span>
                  {currentAnimaticBeat && (
                    <span className="font-mono text-xs px-2 py-0.5 rounded bg-indigo-500/20 text-indigo-300">
                      Beat #{currentAnimaticBeat.idx + 1}/{sortedSeq.length} · {currentAnimaticBeat.card.title}
                    </span>
                  )}
                </div>
                <button
                  onClick={() => {
                    setAnimaticPlaying(false);
                    setAnimaticOpen(false);
                  }}
                  className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
                >
                  <X className="w-4 h-4" />
                </button>
              </div>

              <div className="flex-1 min-h-0 flex items-center justify-center p-6 bg-black/70 relative">
                {currentAnimaticBeat ? (
                  <AnimatePresence mode="wait">
                    <motion.div
                      key={currentAnimaticBeat.card.id}
                      initial={{ opacity: 0, scale: 0.985 }}
                      animate={{ opacity: 1, scale: 1 }}
                      exit={{ opacity: 0, scale: 0.99 }}
                      transition={{ duration: 0.16 }}
                      className="w-full h-full max-w-2xl rounded-2xl border overflow-hidden flex flex-col"
                      style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-strong)" }}
                    >
                      <StoryboardCardContent card={currentAnimaticBeat.card} onPatch={() => {}} />
                    </motion.div>
                  </AnimatePresence>
                ) : (
                  <div className="text-xs opacity-60">Add cards to preview animatic.</div>
                )}
              </div>

              <div className="px-5 py-3 border-t flex items-center gap-3" style={{ borderColor: "var(--border-subtle)" }}>
                <button
                  onClick={() => setAnimaticPlaying(!animaticPlaying)}
                  className="flex items-center gap-1.5 px-4 py-1.5 rounded-xl text-xs font-semibold text-white cursor-pointer"
                  style={{ backgroundColor: "var(--accent)" }}
                >
                  {animaticPlaying ? <Pause className="w-3.5 h-3.5" /> : <Play className="w-3.5 h-3.5" />}
                  {animaticPlaying ? "Pause" : "Play"}
                </button>
                <input
                  type="range"
                  min={0}
                  max={totalRuntime || 1}
                  step={0.05}
                  value={animaticTime}
                  onChange={(e) => setAnimaticTime(Number(e.target.value))}
                  className="flex-1 accent-indigo-500 cursor-pointer"
                />
                <span className="font-mono text-xs">
                  {fmtRuntime(animaticTime)} / {fmtRuntime(totalRuntime)}
                </span>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Delete / Clear Storyboards Confirmation Modal */}
      <AnimatePresence>
        {deleteModalOpen && (
          <motion.div
            key="delete-storyboard-backdrop"
            variants={backdropVariants}
            initial="initial"
            animate="animate"
            exit="exit"
            className="fixed inset-0 z-50 flex items-center justify-center p-4"
            style={{ backgroundColor: "rgba(0,0,0,0.68)", backdropFilter: "blur(8px)" }}
            onClick={() => setDeleteModalOpen(false)}
          >
            <motion.div
              key="delete-storyboard-dialog"
              variants={modalVariants}
              initial="initial"
              animate="animate"
              exit="exit"
              onClick={(e) => e.stopPropagation()}
              className="w-full max-w-md rounded-2xl border p-5 space-y-4 shadow-2xl"
              style={{
                backgroundColor: "var(--bg-elevated)",
                borderColor: "rgba(244, 63, 94, 0.35)",
              }}
            >
              <div className="flex items-start justify-between gap-3">
                <div className="flex items-center gap-2.5">
                  <div className="w-9 h-9 rounded-xl bg-rose-500/15 border border-rose-500/35 text-rose-400 flex items-center justify-center shrink-0">
                    <AlertTriangle className="w-4 h-4" />
                  </div>
                  <div>
                    <h3 className="text-sm font-bold">Manage &amp; Delete Storyboards</h3>
                    <p className="text-[11px] opacity-65">
                      {storyboards.length} storyboard{storyboards.length === 1 ? "" : "s"} in workspace
                    </p>
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => setDeleteModalOpen(false)}
                  className="p-1 rounded-lg hover:bg-white/10 opacity-70 hover:opacity-100 cursor-pointer"
                >
                  <X className="w-4 h-4" />
                </button>
              </div>

              <div className="space-y-2.5">
                {activeBoard && (
                  <>
                    <div
                      className="p-3 rounded-xl border flex items-center justify-between gap-3"
                      style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                    >
                      <div className="min-w-0">
                        <div className="text-xs font-semibold truncate">
                          Clear cards on &ldquo;{activeBoard.name}&rdquo;
                        </div>
                        <div className="text-[10.5px] opacity-65">
                          Removes {boardCards.length} card{boardCards.length === 1 ? "" : "s"} &amp; arrows, keeps empty board
                        </div>
                      </div>
                      <button
                        type="button"
                        disabled={deletingBoards || boardCards.length === 0}
                        onClick={() => void handleClearCurrentBoardCards()}
                        className="px-3 py-1.5 rounded-lg border text-[11px] font-semibold text-amber-300 border-amber-500/40 bg-amber-500/10 hover:bg-amber-500/20 cursor-pointer disabled:opacity-40 shrink-0"
                      >
                        Clear Cards
                      </button>
                    </div>

                    <div
                      className="p-3 rounded-xl border flex items-center justify-between gap-3"
                      style={{ backgroundColor: "var(--bg-surface)", borderColor: "rgba(244,63,94,0.28)" }}
                    >
                      <div className="min-w-0">
                        <div className="text-xs font-semibold text-rose-200 truncate">
                          Delete &ldquo;{activeBoard.name}&rdquo;
                        </div>
                        <div className="text-[10.5px] opacity-65">
                          Permanently deletes this storyboard and its {boardCards.length} card{boardCards.length === 1 ? "" : "s"}
                        </div>
                      </div>
                      <button
                        type="button"
                        disabled={deletingBoards}
                        onClick={() => void handleDeleteCurrentBoard()}
                        className="px-3 py-1.5 rounded-lg text-[11px] font-semibold text-white bg-rose-500 hover:brightness-110 cursor-pointer disabled:opacity-50 shrink-0"
                      >
                        Delete Board
                      </button>
                    </div>
                  </>
                )}

                {storyboards.length > 1 && (
                  <div
                    className="p-3 rounded-xl border space-y-2"
                    style={{
                      backgroundColor: "rgba(244, 63, 94, 0.08)",
                      borderColor: "rgba(244, 63, 94, 0.35)",
                    }}
                  >
                    <div className="flex items-center justify-between gap-3">
                      <div>
                        <div className="text-xs font-bold text-rose-300">
                          Delete All Storyboards ({storyboards.length})
                        </div>
                        <div className="text-[10.5px] opacity-75">
                          Wipes every storyboard, card, and connector permanently
                        </div>
                      </div>
                      {!confirmDeleteAll ? (
                        <button
                          type="button"
                          disabled={deletingBoards}
                          onClick={() => setConfirmDeleteAll(true)}
                          className="px-3 py-1.5 rounded-lg border border-rose-500/50 text-rose-300 hover:bg-rose-500/20 text-[11px] font-semibold cursor-pointer shrink-0"
                        >
                          Delete All
                        </button>
                      ) : (
                        <button
                          type="button"
                          disabled={deletingBoards}
                          onClick={() => void handleDeleteAllBoards()}
                          className="px-3 py-1.5 rounded-lg bg-rose-600 text-white hover:brightness-110 text-[11px] font-bold cursor-pointer shrink-0"
                        >
                          Confirm Delete All ({storyboards.length})
                        </button>
                      )}
                    </div>
                  </div>
                )}
              </div>

              <div className="flex justify-end pt-1">
                <button
                  type="button"
                  onClick={() => setDeleteModalOpen(false)}
                  className="px-3.5 py-1.5 rounded-xl border text-xs font-medium hover:bg-white/5 cursor-pointer"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  Close
                </button>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
};
