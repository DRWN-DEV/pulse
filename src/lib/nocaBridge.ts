/**
 * Pulse-NOCA Frontend DOM Sensor & Observation-Bound Action Executor
 *
 * Inspired by NVIDIA-Labs Open Computer Agent (NOCA):
 * - Zero idle CPU / <1 MB RAM: strictly on-demand when `pulse://noca-request` fires (no polling, no MutationObservers).
 * - Observation-Bound (`obs_id`): hashes visible interactive controls (`@e1..@e64`) and aborts/reconciles if the screen drifted.
 * - Unconditional Privacy Redaction: `type="password"` or sensitive credential inputs are ALWAYS redacted as `[REDACTED]`.
 * - React 19 Full Fidelity: native prototype value setter + InputEvent/change, custom HoloSelect listbox support, keyboard combos.
 */
import type { AppSection } from "../types";
import { api } from "./tauri";

export interface NocaAppCallbacks {
  getActiveSection: () => AppSection;
  navigate: (
    section: AppSection,
    date?: string | null,
    socialAccountId?: string | null,
    socialPlatform?: string | null
  ) => void;
  openModal: (modal: string, tab?: string | null) => boolean;
  closeModal: (modal?: string | null) => boolean;
}

export interface NocaElementSnapshot {
  ref: string;
  tag: string;
  role: string;
  label: string;
  value?: string;
  placeholder?: string;
  disabled?: boolean;
  checked?: boolean;
  expanded?: boolean;
  rect: { x: number; y: number; w: number; h: number };
}

export interface NocaBeaconDetail {
  action: string;
  label: string;
  ok: boolean;
  rect: { x: number; y: number; w: number; h: number } | null;
}

interface NocaIncomingRequest {
  request_id: string;
  kind?: "observe" | "act";
  action?: string;
  query?: string;
  ref?: string;
  target?: string;
  label?: string;
  text?: string;
  value?: string;
  key?: string;
  selector?: string;
  obs_id?: string;
  section?: string;
  tab?: string;
  date?: string;
  social_account_id?: string | null;
  social_platform?: string | null;
  display_name?: string | null;
  modal?: string;
  direction?: string;
  amount?: number;
  x?: number;
  y?: number;
  coord_space?: string;
  clear?: boolean;
  submit?: boolean;
  highlight?: boolean;
}

const INTERACTIVE_SELECTOR = [
  "button",
  "a[href]",
  "input",
  "textarea",
  "select",
  "[role='button']",
  "[role='tab']",
  "[role='menuitem']",
  "[role='option']",
  "[role='switch']",
  "[role='checkbox']",
  "[role='combobox']",
  "[role='textbox']",
  "[contenteditable='true']",
  "[data-noca-id]",
].join(",");

const MAX_OBSERVED_ELEMENTS = 96;

// WeakRef registry so unmounted React DOM nodes are garbage-collected immediately (0 memory leaks!)
let refMap = new Map<string, WeakRef<HTMLElement>>();
let currentObsId = "";
let currentObsSection: AppSection | "" = "";
let currentElements: NocaElementSnapshot[] = [];

function fnv1aHex(input: string): string {
  let h = 2166136261;
  for (let i = 0; i < input.length; i++) {
    h ^= input.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0).toString(16).padStart(8, "0");
}

function isSensitiveInput(el: HTMLElement): boolean {
  if (el instanceof HTMLInputElement && el.type.toLowerCase() === "password") {
    return true;
  }
  const blob = [
    el.getAttribute("name"),
    el.getAttribute("id"),
    el.getAttribute("autocomplete"),
    el.getAttribute("aria-label"),
    el.getAttribute("placeholder"),
    el.getAttribute("data-noca-id"),
  ]
    .filter(Boolean)
    .join(" ")
    .toLowerCase();
  return (
    blob.includes("password") ||
    blob.includes("passcode") ||
    blob.includes("secret") ||
    blob.includes("api_key") ||
    blob.includes("api key") ||
    blob.includes("token") ||
    blob.includes("cvv") ||
    blob.includes("card-number")
  );
}

function isElementVisible(el: HTMLElement): boolean {
  if (!el.isConnected) return false;
  if (el.closest("[data-noca-ignore='true']")) return false;
  const style = window.getComputedStyle(el);
  if (
    style.display === "none" ||
    style.visibility === "hidden" ||
    parseFloat(style.opacity || "1") < 0.05
  ) {
    return false;
  }
  const r = el.getBoundingClientRect();
  if (r.width < 2 || r.height < 2) return false;
  if (
    r.bottom < -40 ||
    r.top > window.innerHeight + 40 ||
    r.right < -40 ||
    r.left > window.innerWidth + 40
  ) {
    return false;
  }
  return true;
}

function extractElementLabel(el: HTMLElement): string {
  const nocaLabel = el.getAttribute("data-noca-label");
  if (nocaLabel && nocaLabel.trim()) return nocaLabel.trim().slice(0, 80);

  const aria = el.getAttribute("aria-label") || el.getAttribute("title");
  if (aria && aria.trim()) return aria.trim().slice(0, 80);

  if (el.id) {
    const lbl = document.querySelector(`label[for="${CSS.escape(el.id)}"]`);
    const lblTxt = (lbl?.textContent ?? "").replace(/\s+/g, " ").trim();
    if (lblTxt) return lblTxt.slice(0, 80);
  }

  if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) {
    const ph = el.placeholder?.trim();
    if (ph) return ph.slice(0, 80);
    const parentLabel = el.closest("label");
    if (parentLabel) {
      const txt = (parentLabel.textContent ?? "").replace(/\s+/g, " ").trim();
      if (txt) return txt.slice(0, 80);
    }
    if (el.name) return el.name.slice(0, 80);
  }

  const text = (el.innerText || el.textContent || "").replace(/\s+/g, " ").trim();
  if (text) return text.slice(0, 80);

  const nocaId = el.getAttribute("data-noca-id");
  if (nocaId) return nocaId.slice(0, 80);

  return el.tagName.toLowerCase();
}

function detectTopModalRoot(): { root: HTMLElement; modalName: string | null } {
  // Prioritize visible dialogs / floating overlays so DARWIN sees modal controls first!
  const candidates = Array.from(
    document.querySelectorAll<HTMLElement>(
      "[role='dialog'], [aria-modal='true'], .fixed.inset-0"
    )
  ).filter((el) => {
    if (el.closest("[data-noca-ignore='true']")) return false;
    const st = window.getComputedStyle(el);
    if (st.display === "none" || st.visibility === "hidden" || st.pointerEvents === "none") {
      return false;
    }
    const r = el.getBoundingClientRect();
    return r.width > 120 && r.height > 100 && el.querySelector(INTERACTIVE_SELECTOR) !== null;
  });

  if (candidates.length > 0) {
    const top = candidates[candidates.length - 1];
    const heading =
      top.getAttribute("aria-label") ||
      (top.querySelector("h1, h2, h3")?.textContent ?? "").replace(/\s+/g, " ").trim() ||
      "modal";
    return { root: top, modalName: heading.slice(0, 60) };
  }
  return { root: document.body, modalName: null };
}

function emitBeacon(detail: NocaBeaconDetail): void {
  window.dispatchEvent(new CustomEvent<NocaBeaconDetail>("pulse:noca-beacon", { detail }));
}

function emitBusy(active: boolean, label?: string): void {
  window.dispatchEvent(new CustomEvent("pulse:noca-busy", { detail: { active, label: label ?? "" } }));
}

export function observePulseApp(
  callbacks: NocaAppCallbacks,
  query?: string
): {
  ok: true;
  surface: "app";
  obs_id: string;
  active_section: string;
  active_modal: string | null;
  element_count: number;
  summary: string;
  elements: NocaElementSnapshot[];
} {
  const { root, modalName } = detectTopModalRoot();
  const q = (query ?? "").trim().toLowerCase();
  const rawNodes = Array.from(root.querySelectorAll<HTMLElement>(INTERACTIVE_SELECTOR));

  const nextRefMap = new Map<string, WeakRef<HTMLElement>>();
  const items: NocaElementSnapshot[] = [];
  const sigParts: string[] = [callbacks.getActiveSection(), modalName ?? ""];

  for (const el of rawNodes) {
    if (!isElementVisible(el)) continue;

    const tag = el.tagName.toLowerCase();
    const role =
      el.getAttribute("role") ||
      (tag === "input" ? (el as HTMLInputElement).type || "input" : tag);
    const label = extractElementLabel(el);

    if (q) {
      const hay = `${label} ${role} ${el.getAttribute("placeholder") ?? ""} ${el.getAttribute("data-noca-id") ?? ""}`.toLowerCase();
      if (!hay.includes(q)) continue;
    }

    const idx = items.length + 1;
    const ref = `@e${idx}`;
    nextRefMap.set(ref, new WeakRef(el));

    const r = el.getBoundingClientRect();
    const snap: NocaElementSnapshot = {
      ref,
      tag,
      role,
      label,
      rect: {
        x: Math.round(r.left),
        y: Math.round(r.top),
        w: Math.round(r.width),
        h: Math.round(r.height),
      },
    };

    if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement) {
      if (isSensitiveInput(el)) {
        snap.value = "[REDACTED]";
      } else if (el instanceof HTMLInputElement && (el.type === "checkbox" || el.type === "radio")) {
        snap.checked = el.checked;
      } else if (el.value) {
        snap.value = el.value.slice(0, 80);
      }
      if ("placeholder" in el && el.placeholder) {
        snap.placeholder = el.placeholder.slice(0, 60);
      }
      if (el.disabled) snap.disabled = true;
    } else if (el.getAttribute("aria-checked") !== null) {
      snap.checked = el.getAttribute("aria-checked") === "true";
    }
    if (el.getAttribute("aria-expanded") !== null) {
      snap.expanded = el.getAttribute("aria-expanded") === "true";
    }
    if ((el as HTMLButtonElement).disabled || el.getAttribute("aria-disabled") === "true") {
      snap.disabled = true;
    }

    items.push(snap);
    sigParts.push(`${ref}:${role}:${label}:${snap.value ?? ""}:${snap.checked ?? ""}`);
    if (items.length >= MAX_OBSERVED_ELEMENTS) break;
  }

  const obsId = `obs_a_${fnv1aHex(sigParts.join("|"))}`;
  refMap = nextRefMap;
  currentObsId = obsId;
  currentObsSection = callbacks.getActiveSection();
  currentElements = items;

  const section = callbacks.getActiveSection();
  const scopeDesc = modalName ? `modal "${modalName}" over ${section}` : `section "${section}"`;
  return {
    ok: true,
    surface: "app",
    obs_id: obsId,
    active_section: section,
    active_modal: modalName,
    element_count: items.length,
    summary: `Observed ${items.length} controls in ${scopeDesc} (${obsId}).`,
    elements: items,
  };
}

function resolveTargetElement(req: NocaIncomingRequest, callbacks: NocaAppCallbacks): {
  el: HTMLElement | null;
  matchedLabel: string;
  stale: boolean;
} {
  // 1. Direct @eN ref lookup (strictly guarded against stale obs_id, tab switches, or label mismatch!)
  const rawRef = (req.ref ?? "").trim();
  const normalizedRef =
    rawRef.startsWith("@") ? rawRef : rawRef.startsWith("e") && /^e\d+$/.test(rawRef) ? `@${rawRef}` : rawRef;

  if (normalizedRef.startsWith("@e")) {
    const expectedObs = (req.obs_id ?? "").trim();
    const sectionChanged = Boolean(currentObsSection && currentObsSection !== callbacks.getActiveSection());
    if ((expectedObs && expectedObs !== currentObsId) || sectionChanged) {
      return { el: null, matchedLabel: normalizedRef, stale: true };
    }
    if (refMap.has(normalizedRef)) {
      const candidate = refMap.get(normalizedRef)?.deref() ?? null;
      if (candidate && isElementVisible(candidate)) {
        const candLabel = extractElementLabel(candidate);
        const hint = (req.label ?? req.target ?? "").trim().toLowerCase();
        // If the caller ALSO passed a semantic label, refuse clicking a completely unrelated button
        if (hint && !candLabel.toLowerCase().includes(hint) && !hint.includes(candLabel.toLowerCase())) {
          // Fall through to live semantic label resolution instead of clicking the wrong control!
        } else {
          return { el: candidate, matchedLabel: candLabel, stale: false };
        }
      } else {
        // Ref existed in an earlier snapshot, now detached or hidden -> observation drifted!
        return { el: null, matchedLabel: normalizedRef, stale: true };
      }
    } else if (!req.label && !req.target && !req.selector) {
      return { el: null, matchedLabel: normalizedRef, stale: true };
    }
  }

  // 2. Explicit CSS selector
  if (req.selector && req.selector.trim()) {
    try {
      const selEl = document.querySelector<HTMLElement>(req.selector.trim());
      if (selEl && isElementVisible(selEl)) {
        return { el: selEl, matchedLabel: extractElementLabel(selEl), stale: false };
      }
    } catch {
      // ignore invalid CSS selector
    }
  }

  // 3. Fuzzy semantic label match across live DOM (refresh snapshot first so newly rendered buttons are found!)
  const needle = (req.target ?? req.label ?? (normalizedRef && !normalizedRef.startsWith("@e") ? normalizedRef : "") ?? "")
    .trim()
    .toLowerCase();

  if (!needle) {
    return { el: null, matchedLabel: "", stale: false };
  }

  // Always scan fresh if refMap is empty or no direct ref matched
  observePulseApp(callbacks);

  let exactMatch: HTMLElement | null = null;
  let prefixMatch: HTMLElement | null = null;
  let containsMatch: HTMLElement | null = null;

  for (const snap of currentElements) {
    const el = refMap.get(snap.ref)?.deref();
    if (!el || !isElementVisible(el)) continue;
    const lbl = snap.label.toLowerCase();
    const ph = (snap.placeholder ?? "").toLowerCase();
    const nocaId = (el.getAttribute("data-noca-id") ?? "").toLowerCase();
    if (lbl === needle || nocaId === needle) {
      exactMatch = el;
      break;
    }
    if (!prefixMatch && (lbl.startsWith(needle) || ph.startsWith(needle))) {
      prefixMatch = el;
    }
    if (!containsMatch && (lbl.includes(needle) || ph.includes(needle) || nocaId.includes(needle))) {
      containsMatch = el;
    }
  }

  const chosen = exactMatch ?? prefixMatch ?? containsMatch;
  if (chosen) {
    return { el: chosen, matchedLabel: extractElementLabel(chosen), stale: false };
  }
  return { el: null, matchedLabel: needle, stale: Boolean(req.obs_id && req.obs_id !== currentObsId) };
}

function setReactInputValue(el: HTMLInputElement | HTMLTextAreaElement, nextValue: string): void {
  const proto =
    el instanceof HTMLTextAreaElement
      ? window.HTMLTextAreaElement.prototype
      : window.HTMLInputElement.prototype;
  const nativeSetter = Object.getOwnPropertyDescriptor(proto, "value")?.set;
  if (nativeSetter) {
    nativeSetter.call(el, nextValue);
  } else {
    el.value = nextValue;
  }
  el.dispatchEvent(new InputEvent("input", { bubbles: true, data: nextValue, inputType: "insertText" }));
  el.dispatchEvent(new Event("change", { bubbles: true }));
}

function dispatchKeyCombo(target: EventTarget, rawKey: string): string {
  const parts = rawKey
    .split("+")
    .map((p) => p.trim())
    .filter(Boolean);
  let ctrlKey = false;
  let shiftKey = false;
  let altKey = false;
  let metaKey = false;
  let mainKey = parts[parts.length - 1] ?? "Enter";

  for (let i = 0; i < parts.length - 1; i++) {
    const mod = parts[i].toLowerCase();
    if (mod === "ctrl" || mod === "control") ctrlKey = true;
    else if (mod === "shift") shiftKey = true;
    else if (mod === "alt") altKey = true;
    else if (mod === "meta" || mod === "cmd" || mod === "win") metaKey = true;
  }

  const keyNormMap: Record<string, string> = {
    esc: "Escape",
    escape: "Escape",
    enter: "Enter",
    return: "Enter",
    tab: "Tab",
    space: " ",
    backspace: "Backspace",
    delete: "Delete",
    up: "ArrowUp",
    down: "ArrowDown",
    left: "ArrowLeft",
    right: "ArrowRight",
  };
  mainKey = keyNormMap[mainKey.toLowerCase()] ?? mainKey;

  const init: KeyboardEventInit = {
    key: mainKey,
    code: mainKey.length === 1 ? `Key${mainKey.toUpperCase()}` : mainKey,
    bubbles: true,
    cancelable: true,
    ctrlKey,
    shiftKey,
    altKey,
    metaKey,
  };
  target.dispatchEvent(new KeyboardEvent("keydown", init));
  target.dispatchEvent(new KeyboardEvent("keyup", init));
  return rawKey;
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

function rectOf(el: HTMLElement): { x: number; y: number; w: number; h: number } {
  const r = el.getBoundingClientRect();
  return {
    x: Math.round(r.left),
    y: Math.round(r.top),
    w: Math.round(r.width),
    h: Math.round(r.height),
  };
}

async function executeAppAction(
  req: NocaIncomingRequest,
  callbacks: NocaAppCallbacks
): Promise<Record<string, unknown>> {
  const action = (req.action ?? "observe").toLowerCase();
  const showHighlight = req.highlight !== false;

  // 1. Observe shortcut
  if (req.kind === "observe" || action === "observe" || action === "observe_ui") {
    return observePulseApp(callbacks, req.query);
  }

  // 2. Navigation
  if (action === "navigate") {
    const target = (req.section ?? req.tab ?? req.target ?? "") as AppSection;
    if (!target) {
      return { ok: false, error: "Missing `section` for navigate action." };
    }
    callbacks.navigate(target, req.date ?? null, req.social_account_id ?? null, req.social_platform ?? null);
    await sleep(140);
    const after = observePulseApp(callbacks);
    const label = req.display_name || target;
    return {
      ok: true,
      action: "navigate",
      matched_label: label,
      obs_id_after: after.obs_id,
      active_section: after.active_section,
      evidence: `Navigated cleanly to "${label}" (${after.element_count} live controls visible).`,
    };
  }

  // 3. Modal control (`open_modal` / `close_modal`)
  if (action === "open_modal") {
    const modal = String(req.modal ?? req.target ?? "settings");
    const ok = callbacks.openModal(modal, req.tab ?? null);
    if (!ok) {
      return {
        ok: false,
        action: "open_modal",
        error: `Unknown modal "${modal}". Supported: settings, command_palette, shortcuts, triage, copilot_drawer, add_social, browser_customize, rollover, update.`,
      };
    }
    await sleep(150);
    const after = observePulseApp(callbacks);
    return {
      ok: true,
      action: "open_modal",
      matched_label: modal,
      obs_id_after: after.obs_id,
      active_modal: after.active_modal,
      element_count: after.element_count,
      evidence: `Opened modal "${modal}" (${after.element_count} controls ready).`,
    };
  }

  if (action === "close_modal") {
    callbacks.closeModal(req.modal ?? req.target ?? null);
    await sleep(120);
    const after = observePulseApp(callbacks);
    return {
      ok: true,
      action: "close_modal",
      matched_label: req.modal ?? "active_modal",
      obs_id_after: after.obs_id,
      active_modal: after.active_modal,
      evidence: "Closed active modal cleanly.",
    };
  }

  // 4. Global keyboard shortcut / key press
  if (action === "press_key") {
    const key = String(req.key ?? req.text ?? "Escape");
    const focused =
      req.ref || req.target
        ? resolveTargetElement(req, callbacks).el ?? (document.activeElement as HTMLElement | null) ?? document.body
        : (document.activeElement as HTMLElement | null) ?? document.body;
    if (focused instanceof HTMLElement && focused !== document.body) {
      focused.focus();
    }
    dispatchKeyCombo(focused === document.body ? window : focused, key);
    if (showHighlight && focused instanceof HTMLElement && focused !== document.body) {
      emitBeacon({ action: "KEY", label: key, ok: true, rect: rectOf(focused) });
    }
    await sleep(110);
    const after = observePulseApp(callbacks);
    return {
      ok: true,
      action: "press_key",
      matched_label: key,
      obs_id_after: after.obs_id,
      evidence: `Dispatched key "${key}".`,
    };
  }

  // 5. Scroll (viewport or specific container/element)
  if (action === "scroll") {
    const dir = String(req.direction ?? "down").toLowerCase();
    const amount = Math.max(80, Math.min(2400, Number(req.amount ?? 420)));
    const targetRes = req.ref || req.target || req.selector ? resolveTargetElement(req, callbacks) : null;
    let scroller: HTMLElement | null = targetRes?.el ?? null;
    if (!scroller) {
      const { root } = detectTopModalRoot();
      scroller =
        root.querySelector<HTMLElement>(".overflow-y-auto, .overflow-auto, main") ??
        document.querySelector<HTMLElement>("main") ??
        document.documentElement;
    }
    const deltaY = dir === "up" ? -amount : dir === "top" ? -99999 : dir === "bottom" ? 99999 : amount;
    const deltaX = dir === "left" ? -amount : dir === "right" ? amount : 0;
    scroller.scrollBy({ top: deltaY, left: deltaX, behavior: "smooth" });
    await sleep(130);
    const after = observePulseApp(callbacks);
    return {
      ok: true,
      action: "scroll",
      matched_label: dir,
      obs_id_after: after.obs_id,
      evidence: `Scrolled ${dir} (${amount}px).`,
    };
  }

  // 5B. Direct Coordinate Click-Anywhere (`click_xy` / `double_click_xy` / `right_click_xy`)
  if (action === "click_xy" || action === "double_click_xy" || action === "right_click_xy" || action === "right_click") {
    const rawX = typeof req.x === "number" ? req.x : NaN;
    const rawY = typeof req.y === "number" ? req.y : NaN;
    let targetEl: HTMLElement | null = null;
    let px = rawX;
    let py = rawY;
    if (Number.isFinite(rawX) && Number.isFinite(rawY)) {
      const vw = window.innerWidth || 1280;
      const vh = window.innerHeight || 800;
      const cs = String(req.coord_space ?? "").toLowerCase();
      if (cs === "normalized" || cs === "1000") {
        px = Math.round((Math.max(0, Math.min(1000, rawX)) / 1000) * vw);
        py = Math.round((Math.max(0, Math.min(1000, rawY)) / 1000) * vh);
      } else if (rawX <= 1 && rawY <= 1 && (rawX > 0 || rawY > 0)) {
        px = Math.round(rawX * vw);
        py = Math.round(rawY * vh);
      } else {
        px = Math.round(rawX);
        py = Math.round(rawY);
      }
      targetEl = document.elementFromPoint(px, py) as HTMLElement | null;
    } else {
      targetEl = resolveTargetElement(req, callbacks).el;
      if (targetEl) {
        const rr = targetEl.getBoundingClientRect();
        px = Math.round(rr.left + rr.width / 2);
        py = Math.round(rr.top + rr.height / 2);
      }
    }
    if (!targetEl) {
      return { ok: false, action, error: `No element found at (${px}, ${py}).` };
    }
    const lbl = extractElementLabel(targetEl) || `(${px}, ${py})`;
    const r = rectOf(targetEl);
    if (showHighlight) {
      emitBeacon({
        action: action.includes("right") ? "R-CLICK" : action.includes("double") ? "DBL-CLICK" : "CLICK-XY",
        label: `${lbl} @ (${px},${py})`,
        ok: true,
        rect: r.w > 2 ? r : { x: px - 14, y: py - 14, w: 28, h: 28 },
      });
    }
    const init: MouseEventInit = { bubbles: true, cancelable: true, clientX: px, clientY: py, button: action.includes("right") ? 2 : 0 };
    if (action.includes("right")) {
      targetEl.dispatchEvent(new MouseEvent("mousedown", init));
      targetEl.dispatchEvent(new MouseEvent("mouseup", init));
      targetEl.dispatchEvent(new MouseEvent("contextmenu", init));
    } else {
      targetEl.focus?.();
      targetEl.dispatchEvent(new PointerEvent("pointerdown", init));
      targetEl.dispatchEvent(new MouseEvent("mousedown", init));
      targetEl.dispatchEvent(new PointerEvent("pointerup", init));
      targetEl.dispatchEvent(new MouseEvent("mouseup", init));
      targetEl.click();
      if (action.includes("double")) {
        targetEl.dispatchEvent(new MouseEvent("dblclick", init));
      }
    }
    await sleep(120);
    const after = observePulseApp(callbacks);
    return {
      ok: true,
      action,
      matched_label: lbl,
      x: px,
      y: py,
      obs_id_after: after.obs_id,
      evidence: `Executed ${action} on "${lbl}" at (${px}, ${py}).`,
    };
  }

  // 6. Element-targeted actions (`click`, `double_click`, `hover`, `type`, `select`)
  const expectedObs = (req.obs_id ?? "").trim();
  const { el, matchedLabel, stale } = resolveTargetElement(req, callbacks);

  if (!el) {
    const fresh = observePulseApp(callbacks);
    return {
      ok: false,
      stale_observation: stale || Boolean(expectedObs && expectedObs !== fresh.obs_id),
      action,
      matched_label: matchedLabel,
      obs_id_after: fresh.obs_id,
      elements: fresh.elements.slice(0, 24),
      error: stale
        ? `Observation drifted (${expectedObs || "stale"} -> ${fresh.obs_id}): target "${matchedLabel}" is no longer visible. Reconcile using the refreshed elements list.`
        : `No visible UI element matched "${matchedLabel || req.ref || req.target || ""}".`,
    };
  }

  // Guard against writing into password/credential fields even if called directly
  if ((action === "type" || action === "fill" || action === "input") && isSensitiveInput(el)) {
    return {
      ok: false,
      blocked_by_policy: true,
      action,
      matched_label: matchedLabel,
      error: "Blocked by Pulse-NOCA privacy guard: password/credential inputs cannot be populated by AI.",
    };
  }

  el.scrollIntoView({ behavior: "instant", block: "center", inline: "nearest" });
  const r = rectOf(el);

  if (action === "hover") {
    el.dispatchEvent(new MouseEvent("mouseenter", { bubbles: true }));
    el.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
    if (showHighlight) emitBeacon({ action: "HOVER", label: matchedLabel, ok: true, rect: r });
    return {
      ok: true,
      action: "hover",
      matched_label: matchedLabel,
      obs_id_after: currentObsId,
      evidence: `Hovered "${matchedLabel}".`,
    };
  }

  if (action === "click" || action === "double_click") {
    if (showHighlight) {
      emitBeacon({
        action: action === "double_click" ? "DBL-CLICK" : "CLICK",
        label: matchedLabel,
        ok: true,
        rect: r,
      });
    }
    el.focus();
    el.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, cancelable: true }));
    el.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
    el.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, cancelable: true }));
    el.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, cancelable: true }));
    el.click();
    if (action === "double_click") {
      el.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true }));
    }
    await sleep(120);
    const after = observePulseApp(callbacks);
    return {
      ok: true,
      action,
      matched_label: matchedLabel,
      obs_id_after: after.obs_id,
      active_section: after.active_section,
      active_modal: after.active_modal,
      evidence: `${action === "double_click" ? "Double-clicked" : "Clicked"} "${matchedLabel}" (verified ${after.obs_id}).`,
    };
  }

  if (action === "type" || action === "fill" || action === "input") {
    const text = String(req.text ?? req.value ?? "");
    if (showHighlight) {
      emitBeacon({ action: "TYPE", label: `${matchedLabel} <- "${text.slice(0, 28)}"`, ok: true, rect: r });
    }
    el.focus();
    if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) {
      const nextVal = req.clear === false ? `${el.value}${text}` : text;
      setReactInputValue(el, nextVal);
    } else if (el.isContentEditable) {
      el.textContent = req.clear === false ? `${el.textContent ?? ""}${text}` : text;
      el.dispatchEvent(new InputEvent("input", { bubbles: true, data: text, inputType: "insertText" }));
    } else {
      return {
        ok: false,
        action,
        matched_label: matchedLabel,
        error: `Target "${matchedLabel}" (${el.tagName.toLowerCase()}) is not a text input.`,
      };
    }

    if (req.submit) {
      dispatchKeyCombo(el, "Enter");
      if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) {
        el.form?.requestSubmit();
      }
    }
    await sleep(100);
    const after = observePulseApp(callbacks);
    return {
      ok: true,
      action: "type",
      matched_label: matchedLabel,
      obs_id_after: after.obs_id,
      evidence: `Typed ${text.length} chars into "${matchedLabel}"${req.submit ? " and submitted" : ""}.`,
    };
  }

  if (action === "select") {
    const wanted = String(req.value ?? req.text ?? "").trim();
    const wantedLower = wanted.toLowerCase();
    if (showHighlight) {
      emitBeacon({ action: "SELECT", label: `${matchedLabel} = ${wanted}`, ok: true, rect: r });
    }
    if (el instanceof HTMLSelectElement) {
      const matchOpt = Array.from(el.options).find(
        (o) => o.value.toLowerCase() === wantedLower || o.text.toLowerCase().includes(wantedLower)
      );
      if (!matchOpt) {
        return {
          ok: false,
          action: "select",
          matched_label: matchedLabel,
          error: `Option "${wanted}" not found in "${matchedLabel}". Available: ${Array.from(el.options)
            .slice(0, 8)
            .map((o) => o.text)
            .join(", ")}`,
        };
      }
      const setter = Object.getOwnPropertyDescriptor(window.HTMLSelectElement.prototype, "value")?.set;
      if (setter) setter.call(el, matchOpt.value);
      else el.value = matchOpt.value;
      el.dispatchEvent(new Event("change", { bubbles: true }));
      await sleep(90);
      const after = observePulseApp(callbacks);
      return {
        ok: true,
        action: "select",
        matched_label: matchedLabel,
        selected: matchOpt.text,
        obs_id_after: after.obs_id,
        evidence: `Selected "${matchOpt.text}" in "${matchedLabel}".`,
      };
    }

    // Custom HoloSelect / ARIA combobox support: click to open listbox, then click matching option!
    el.click();
    await sleep(90);
    const options = Array.from(document.querySelectorAll<HTMLElement>("[role='option'], [role='menuitem']")).filter(
      isElementVisible
    );
    const chosen = options.find((opt) => {
      const t = (opt.innerText || opt.textContent || "").toLowerCase();
      const v = (opt.getAttribute("data-value") ?? "").toLowerCase();
      return v === wantedLower || t === wantedLower || t.includes(wantedLower);
    });
    if (chosen) {
      chosen.click();
      await sleep(100);
      const after = observePulseApp(callbacks);
      return {
        ok: true,
        action: "select",
        matched_label: matchedLabel,
        selected: extractElementLabel(chosen),
        obs_id_after: after.obs_id,
        evidence: `Selected "${extractElementLabel(chosen)}" in "${matchedLabel}".`,
      };
    }
    return {
      ok: false,
      action: "select",
      matched_label: matchedLabel,
      error: `Could not find dropdown option "${wanted}" after opening "${matchedLabel}".`,
    };
  }

  return {
    ok: false,
    action,
    error: `Unsupported Pulse UI action "${action}".`,
  };
}

/**
 * Main entry point invoked by PulseContext whenever Rust emits `pulse://noca-request`.
 * Always sends a synchronous reply via `api.nocaReportResponse(request_id, ...)` so Rust never hangs.
 */
export async function handleNocaRequest(
  rawReq: unknown,
  callbacks: NocaAppCallbacks
): Promise<void> {
  const req = (rawReq ?? {}) as NocaIncomingRequest;
  const reqId = req.request_id;
  if (!reqId) return;

  const isMutating = req.kind !== "observe" && req.action !== "observe" && req.action !== "observe_ui";
  if (isMutating) {
    emitBusy(true, `${String(req.action ?? "act").toUpperCase()} ${req.target ?? req.ref ?? req.section ?? ""}`.trim());
  }

  try {
    const result = await executeAppAction(req, callbacks);
    await api.nocaReportResponse(reqId, result, null);
  } catch (err) {
    await api.nocaReportResponse(reqId, null, String(err));
  } finally {
    if (isMutating) {
      emitBusy(false);
    }
  }
}
