import type { EdgeAnchor } from "../../types";

export type SideAnchor = "top" | "right" | "bottom" | "left";

export interface CardRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface Point {
  x: number;
  y: number;
}

export interface ConnectorGeometry {
  path: string;
  start: Point;
  end: Point;
  mid: Point;
  arrowPoints: string;
  fromSide: SideAnchor;
  toSide: SideAnchor;
}

export const SIDE_ANCHORS: SideAnchor[] = ["top", "right", "bottom", "left"];

export function getPortPoint(rect: CardRect, side: SideAnchor): { point: Point; normal: Point } {
  switch (side) {
    case "top":
      return { point: { x: rect.x + rect.width / 2, y: rect.y }, normal: { x: 0, y: -1 } };
    case "right":
      return { point: { x: rect.x + rect.width, y: rect.y + rect.height / 2 }, normal: { x: 1, y: 0 } };
    case "bottom":
      return { point: { x: rect.x + rect.width / 2, y: rect.y + rect.height }, normal: { x: 0, y: 1 } };
    case "left":
      return { point: { x: rect.x, y: rect.y + rect.height / 2 }, normal: { x: -1, y: 0 } };
  }
}

export function resolveAnchors(
  fromRect: CardRect,
  toRect: CardRect,
  fromAnchor: EdgeAnchor,
  toAnchor: EdgeAnchor
): { fromSide: SideAnchor; toSide: SideAnchor } {
  const fx = fromRect.x + fromRect.width / 2;
  const fy = fromRect.y + fromRect.height / 2;
  const tx = toRect.x + toRect.width / 2;
  const ty = toRect.y + toRect.height / 2;
  const dx = tx - fx;
  const dy = ty - fy;

  const autoFrom: SideAnchor =
    Math.abs(dx) >= Math.abs(dy) ? (dx >= 0 ? "right" : "left") : dy >= 0 ? "bottom" : "top";
  const autoTo: SideAnchor =
    Math.abs(dx) >= Math.abs(dy) ? (dx >= 0 ? "left" : "right") : dy >= 0 ? "top" : "bottom";

  return {
    fromSide: fromAnchor === "auto" ? autoFrom : fromAnchor,
    toSide: toAnchor === "auto" ? autoTo : toAnchor,
  };
}

function buildArrowPolygon(tip: Point, angleRad: number, length = 11, halfWidth = 5.2): string {
  const cos = Math.cos(angleRad);
  const sin = Math.sin(angleRad);
  const baseX = tip.x - cos * length;
  const baseY = tip.y - sin * length;
  const leftX = baseX - sin * halfWidth;
  const leftY = baseY + cos * halfWidth;
  const rightX = baseX + sin * halfWidth;
  const rightY = baseY - cos * halfWidth;
  return `${tip.x.toFixed(1)},${tip.y.toFixed(1)} ${leftX.toFixed(1)},${leftY.toFixed(1)} ${rightX.toFixed(1)},${rightY.toFixed(1)}`;
}

export function buildConnectorGeometry(
  fromRect: CardRect,
  toRect: CardRect,
  fromAnchor: EdgeAnchor,
  toAnchor: EdgeAnchor
): ConnectorGeometry {
  const { fromSide, toSide } = resolveAnchors(fromRect, toRect, fromAnchor, toAnchor);
  const s = getPortPoint(fromRect, fromSide);
  const e = getPortPoint(toRect, toSide);

  // Pull end slightly outside border so arrowhead tip kisses the card frame cleanly
  const start: Point = {
    x: s.point.x + s.normal.x * 2,
    y: s.point.y + s.normal.y * 2,
  };
  const tip: Point = {
    x: e.point.x + e.normal.x * 3,
    y: e.point.y + e.normal.y * 3,
  };
  const curveEnd: Point = {
    x: tip.x + e.normal.x * 7,
    y: tip.y + e.normal.y * 7,
  };

  const dist = Math.hypot(curveEnd.x - start.x, curveEnd.y - start.y);
  const dx = curveEnd.x - start.x;
  const dy = curveEnd.y - start.y;
  const facingForward =
    dx * s.normal.x + dy * s.normal.y > 0 && -dx * e.normal.x - dy * e.normal.y > 0;
  const handle = facingForward
    ? Math.min(180, Math.max(8, dist * 0.42))
    : Math.min(190, Math.max(44, dist * 0.42));

  const c1: Point = {
    x: start.x + s.normal.x * handle,
    y: start.y + s.normal.y * handle,
  };
  const c2: Point = {
    x: curveEnd.x + e.normal.x * handle,
    y: curveEnd.y + e.normal.y * handle,
  };

  const path = `M ${start.x.toFixed(1)} ${start.y.toFixed(1)} C ${c1.x.toFixed(1)} ${c1.y.toFixed(1)}, ${c2.x.toFixed(1)} ${c2.y.toFixed(1)}, ${curveEnd.x.toFixed(1)} ${curveEnd.y.toFixed(1)}`;

  // Exact cubic Bézier evaluation at t = 0.5
  const mid: Point = {
    x: 0.125 * start.x + 0.375 * c1.x + 0.375 * c2.x + 0.125 * curveEnd.x,
    y: 0.125 * start.y + 0.375 * c1.y + 0.375 * c2.y + 0.125 * curveEnd.y,
  };

  // Arrow points directly into the target port (-normal direction)
  const angle = Math.atan2(-e.normal.y, -e.normal.x);
  const arrowPoints = buildArrowPolygon(tip, angle);

  return { path, start, end: tip, mid, arrowPoints, fromSide, toSide };
}

export function buildDraftWireGeometry(
  fromRect: CardRect,
  fromSide: SideAnchor,
  targetPoint: Point,
  snappedTarget?: { rect: CardRect; side: SideAnchor } | null
): { path: string; arrowPoints: string; start: Point } {
  if (snappedTarget) {
    const g = buildConnectorGeometry(fromRect, snappedTarget.rect, fromSide, snappedTarget.side);
    return { path: g.path, arrowPoints: g.arrowPoints, start: g.start };
  }

  const s = getPortPoint(fromRect, fromSide);
  const start: Point = {
    x: s.point.x + s.normal.x * 2,
    y: s.point.y + s.normal.y * 2,
  };
  const dist = Math.hypot(targetPoint.x - start.x, targetPoint.y - start.y);
  const handle = Math.min(160, Math.max(42, dist * 0.38));

  const c1: Point = {
    x: start.x + s.normal.x * handle,
    y: start.y + s.normal.y * handle,
  };
  // Ease approach tangent softly toward cursor direction
  const dx = targetPoint.x - c1.x;
  const dy = targetPoint.y - c1.y;
  const c2: Point = {
    x: targetPoint.x - dx * 0.25,
    y: targetPoint.y - dy * 0.25,
  };

  const path = `M ${start.x.toFixed(1)} ${start.y.toFixed(1)} C ${c1.x.toFixed(1)} ${c1.y.toFixed(1)}, ${c2.x.toFixed(1)} ${c2.y.toFixed(1)}, ${targetPoint.x.toFixed(1)} ${targetPoint.y.toFixed(1)}`;
  const angle = Math.atan2(targetPoint.y - c2.y, targetPoint.x - c2.x);
  const arrowPoints = buildArrowPolygon(targetPoint, angle, 10, 4.8);
  return { path, arrowPoints, start };
}

export function findNearestDropTarget(
  point: Point,
  fromCardId: string,
  cards: { id: string; rect: CardRect }[],
  portSnapRadius = 28
): { cardId: string; anchor: EdgeAnchor; snappedSide?: SideAnchor; rect: CardRect } | null {
  // 1. Check magnetic port proximity first across all other cards
  let bestPort: { cardId: string; side: SideAnchor; dist: number; rect: CardRect } | null = null;
  for (const c of cards) {
    if (c.id === fromCardId) continue;
    for (const side of SIDE_ANCHORS) {
      const { point: p } = getPortPoint(c.rect, side);
      const d = Math.hypot(point.x - p.x, point.y - p.y);
      if (d <= portSnapRadius && (!bestPort || d < bestPort.dist)) {
        bestPort = { cardId: c.id, side, dist: d, rect: c.rect };
      }
    }
  }
  if (bestPort) {
    return {
      cardId: bestPort.cardId,
      anchor: bestPort.side,
      snappedSide: bestPort.side,
      rect: bestPort.rect,
    };
  }

  // 2. Fall back to dropping anywhere inside another card body -> auto smart routing
  for (const c of cards) {
    if (c.id === fromCardId) continue;
    const r = c.rect;
    if (
      point.x >= r.x - 6 &&
      point.x <= r.x + r.width + 6 &&
      point.y >= r.y - 6 &&
      point.y <= r.y + r.height + 6
    ) {
      return { cardId: c.id, anchor: "auto", rect: r };
    }
  }

  return null;
}
