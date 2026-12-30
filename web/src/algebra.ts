import init, {
  apply_move,
  initial_state,
  render_typst,
  snapshot,
} from "./generated/aljabar/aljabar.js";

type Snapshot = {
  id: number;
  key: string;
  pretty: string;
  lhs_svg: string;
  rhs_svg: string;
  solved: boolean;
  hint: string;
};

function required<T extends HTMLElement>(id: string): T {
  const element = document.getElementById(id);
  if (!element) throw new Error(`Missing #${id}`);
  return element as T;
}

function svgDataUri(svg: string): string {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

function parseSvg(markup: string): SVGSVGElement | null {
  if (!markup) return null;
  const parsed = new DOMParser().parseFromString(markup, "image/svg+xml");
  if (parsed.documentElement.localName !== "svg") return null;
  return document.importNode(parsed.documentElement, true) as unknown as SVGSVGElement;
}

function atomLabel(what: string): string {
  return what === "pi" ? "π" : what;
}

export async function startAlgebra(): Promise<void> {
  const leftSide = required<HTMLElement>("aljabar-left");
  const rightSide = required<HTMLElement>("aljabar-right");
  const board = required<HTMLElement>("aljabar-board");
  const match = required<HTMLElement>("aljabar-match");
  const hint = required<HTMLElement>("aljabar-hint");
  const undoButton = required<HTMLButtonElement>("aljabar-undo");
  const resetButton = required<HTMLButtonElement>("aljabar-reset");

  try {
    await init({
      module_or_path: new URL("aljabar_bg.wasm", document.baseURI),
    });
  } catch (error) {
    console.error("Failed to load aljabar wasm", error);
    hint.textContent = "Could not load the algebra module.";
    return;
  }

  for (const holder of document.querySelectorAll<HTMLElement>("[data-typst]")) {
    const source = holder.dataset.typst ?? "";
    const svg = render_typst(source);
    if (!svg) {
      holder.textContent = source;
      continue;
    }
    const img = document.createElement("img");
    img.src = svgDataUri(svg);
    img.alt = source;
    img.draggable = false;
    holder.replaceChildren(img);
  }

  let past: Snapshot[] = [];
  let current = JSON.parse(snapshot(initial_state())) as Snapshot;
  let drag: {
    pointerId: number;
    moveId: string;
    sourceSide: string;
    startX: number;
    startY: number;
    moved: boolean;
    group: SVGGElement;
    svg: SVGSVGElement;
    ghost: SVGSVGElement | null;
  } | null = null;

  function clearDropTargets(): void {
    for (const side of board.querySelectorAll(".alj-side")) {
      side.classList.remove("is-drop-target");
    }
  }

  function dropSideAt(x: number, y: number): string | null {
    const element = document.elementFromPoint(x, y);
    const side = element?.closest<HTMLElement>(".alj-side");
    return side?.dataset.side ?? null;
  }

  function contentBBox(group: SVGGElement): DOMRect {
    const hitbox = group.querySelector<SVGRectElement>(".alj-hitbox");
    if (hitbox) hitbox.style.display = "none";
    const bbox = group.getBBox();
    if (hitbox) hitbox.style.display = "";
    return bbox;
  }

  function rootBBox(svg: SVGSVGElement, group: SVGGElement): DOMRect {
    const bbox = contentBBox(group);
    const groupCTM = group.getCTM();
    const rootCTM = svg.getCTM();
    if (!groupCTM || !rootCTM) return group.getBoundingClientRect();
    const matrix = rootCTM.inverse().multiply(groupCTM);
    const points = [
      new DOMPoint(bbox.x, bbox.y),
      new DOMPoint(bbox.x + bbox.width, bbox.y),
      new DOMPoint(bbox.x, bbox.y + bbox.height),
      new DOMPoint(bbox.x + bbox.width, bbox.y + bbox.height),
    ].map((point) => point.matrixTransform(matrix));
    const left = Math.min(...points.map((p) => p.x));
    const top = Math.min(...points.map((p) => p.y));
    const right = Math.max(...points.map((p) => p.x));
    const bottom = Math.max(...points.map((p) => p.y));
    return new DOMRect(left, top, right - left, bottom - top);
  }

  function createGhost(svg: SVGSVGElement, group: SVGGElement, x: number, y: number): SVGSVGElement {
    const rect = group.getBoundingClientRect();
    const bbox = rootBBox(svg, group);
    const groupCTM = group.getCTM();
    const rootCTM = svg.getCTM();
    const matrix =
      groupCTM && rootCTM ? rootCTM.inverse().multiply(groupCTM) : new DOMMatrix();

    const ghost = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    ghost.setAttribute("class", "alj-drag-ghost");
    ghost.setAttribute("viewBox", `${bbox.x} ${bbox.y} ${bbox.width} ${bbox.height}`);
    ghost.setAttribute("width", String(rect.width));
    ghost.setAttribute("height", String(rect.height));
    ghost.style.width = `${rect.width}px`;
    ghost.style.height = `${rect.height}px`;
    ghost.style.left = `${x}px`;
    ghost.style.top = `${y}px`;

    const defs = svg.querySelector("defs");
    if (defs) ghost.append(defs.cloneNode(true));

    const cloneGroup = group.cloneNode(true) as SVGGElement;
    for (const hitbox of cloneGroup.querySelectorAll(".alj-hitbox")) hitbox.remove();
    cloneGroup.classList.remove("alj-move", "is-dragging");
    for (const attr of ["tabindex", "role", "aria-label", "data-move-id", "data-typst-label", "transform"]) {
      cloneGroup.removeAttribute(attr);
    }
    const holder = document.createElementNS("http://www.w3.org/2000/svg", "g");
    holder.setAttribute(
      "transform",
      `matrix(${matrix.a} ${matrix.b} ${matrix.c} ${matrix.d} ${matrix.e} ${matrix.f})`,
    );
    holder.append(cloneGroup);
    ghost.append(holder);
    document.body.append(ghost);
    return ghost;
  }

  function moveGhost(ghost: SVGSVGElement, x: number, y: number): void {
    ghost.style.left = `${x}px`;
    ghost.style.top = `${y}px`;
  }

  function endDrag(): void {
    if (drag) {
      drag.group.classList.remove("is-dragging");
      drag.ghost?.remove();
    }
    drag = null;
    clearDropTargets();
  }

  function apply(moveId: string): void {
    if (current.solved) return;
    const nextId = apply_move(current.id, moveId);
    if (nextId === current.id) return;
    past.push(current);
    current = JSON.parse(snapshot(nextId)) as Snapshot;
    render();
  }

  function attachMove(group: SVGGElement, side: "left" | "right", svg: SVGSVGElement): void {
    const label = group.getAttribute("data-typst-label") ?? "";
    const prefix = `alj-${side}-`;
    if (!label.startsWith(prefix)) return;
    const what = label.slice(prefix.length);
    const moveId = `${side}:${what}`;

    group.classList.add("alj-move");
    group.setAttribute("data-move-id", moveId);
    group.setAttribute("tabindex", "0");
    group.setAttribute("role", "button");
    group.setAttribute(
      "aria-label",
      what === "sqrt"
        ? "Move the square root across the equals sign"
        : `Move ${atomLabel(what)} across the equals sign`,
    );

    const bbox = group.getBBox();
    const pad = 6;
    const hitbox = document.createElementNS("http://www.w3.org/2000/svg", "rect");
    hitbox.setAttribute("class", "alj-hitbox");
    hitbox.setAttribute("x", String(bbox.x - pad));
    hitbox.setAttribute("y", String(bbox.y - pad));
    hitbox.setAttribute("width", String(bbox.width + pad * 2));
    hitbox.setAttribute("height", String(bbox.height + pad * 2));
    hitbox.setAttribute("fill", "transparent");
    hitbox.setAttribute("stroke", "none");
    hitbox.setAttribute("pointer-events", "all");
    group.insertBefore(hitbox, group.firstChild);

    group.addEventListener("pointerdown", (event) => {
      if (event.button !== 0 || drag || current.solved) return;
      event.preventDefault();
      drag = {
        pointerId: event.pointerId,
        moveId,
        sourceSide: side,
        startX: event.clientX,
        startY: event.clientY,
        moved: false,
        group,
        svg,
        ghost: null,
      };
      group.setPointerCapture(event.pointerId);
      group.classList.add("is-dragging");
    });

    group.addEventListener("pointermove", (event) => {
      if (!drag || drag.pointerId !== event.pointerId) return;
      const dx = event.clientX - drag.startX;
      const dy = event.clientY - drag.startY;
      if (!drag.moved && dx * dx + dy * dy >= 16) {
        drag.moved = true;
        drag.ghost = createGhost(drag.svg, drag.group, event.clientX, event.clientY);
      }
      if (!drag.moved) return;
      if (drag.ghost) moveGhost(drag.ghost, event.clientX, event.clientY);
      const target = dropSideAt(event.clientX, event.clientY);
      for (const sideElement of board.querySelectorAll<HTMLElement>(".alj-side")) {
        sideElement.classList.toggle(
          "is-drop-target",
          sideElement.dataset.side === target && target !== side,
        );
      }
    });

    group.addEventListener("pointerup", (event) => {
      if (!drag || drag.pointerId !== event.pointerId) return;
      const target = dropSideAt(event.clientX, event.clientY);
      const shouldApply = !drag.moved || (target !== null && target !== side);
      const moveIdToApply = drag.moveId;
      endDrag();
      if (shouldApply) apply(moveIdToApply);
    });

    group.addEventListener("pointercancel", () => {
      if (drag?.group === group) endDrag();
    });
    group.addEventListener("lostpointercapture", () => {
      if (drag?.group === group) endDrag();
    });
    group.addEventListener("keydown", (event) => {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        apply(moveId);
      }
    });
  }

  function renderSide(container: HTMLElement, markup: string, side: "left" | "right"): void {
    container.replaceChildren();
    const svg = parseSvg(markup);
    if (!svg) return;
    svg.classList.add("alj-equation-svg");
    container.append(svg);
    for (const group of svg.querySelectorAll<SVGGElement>("g[data-typst-label]")) {
      attachMove(group, side, svg);
    }
  }

  function render(): void {
    board.dataset.equation = current.key;
    board.ariaLabel = `Current equation: ${current.pretty}`;
    board.classList.toggle("is-solved", current.solved);

    renderSide(leftSide, current.lhs_svg, "left");
    renderSide(rightSide, current.rhs_svg, "right");

    hint.textContent = current.hint;
    match.hidden = !current.solved;
    undoButton.disabled = past.length === 0;
    resetButton.disabled = past.length === 0 && !current.solved;
  }

  undoButton.addEventListener("click", () => {
    const previous = past.pop();
    if (!previous) return;
    current = previous;
    render();
  });
  resetButton.addEventListener("click", () => {
    past = [];
    current = JSON.parse(snapshot(initial_state())) as Snapshot;
    render();
  });

  render();
}
