import {
  createCanvasSession,
  createObservable,
  createPlot,
  type CanvasSession,
  type ObservableSeries,
} from "ruviz";
import { startAlgebra } from "./algebra";
import {
  DEFAULT_TRANSFORM,
  FIELDS,
  TRANSFORM_BOUNDS,
  TRANSFORMS,
  axisTransformLabel,
  createRow,
  fieldError,
  formatCell,
  formatEquation,
  lineThroughPoints,
  lineXDomain,
  lineYValues,
  nextSort,
  normalizeTransform,
  parseStoredRows,
  period,
  plotPoints,
  sortRows,
  type AxisKey,
  type Field,
  type PlotPoint,
  type Row,
  type Snapshot,
  type Sort,
  type SortKey,
  type Transform,
  type TransformKind,
} from "./table";

type WasmExports = {
  game_state?: () => number;
  game_swing_count?: () => number;
  game_length?: () => number;
  game_angle_deg?: () => number;
  game_elapsed?: () => number;
  set_running?: (running: number) => void;
  rearm_run?: () => void;
  game_complete_setup?: () => void;
};

// Build-time flag: false in production builds so the debug block is dropped.
declare const __DEBUG__: boolean;

// Global function defined by the classic script mq_js_bundle.js.
declare const load: (wasmPath: string) => void;

function wasm(): WasmExports | undefined {
  return (globalThis as { wasm_exports?: WasmExports }).wasm_exports;
}

function required<T extends HTMLElement>(id: string): T {
  const element = document.getElementById(id);
  if (!element) throw new Error(`Missing #${id}`);
  return element as T;
}

// Mirrors PlayState in experiment/src/game.rs.
const PlayState = {
  Setup: 0,
  Stopped: 1,
  Running: 2,
  read(): 0 | 1 | 2 {
    const raw = wasm()?.game_state?.();
    return raw === PlayState.Stopped || raw === PlayState.Running
      ? raw
      : PlayState.Setup;
  },
} as const;
type PlayState = (typeof PlayState)["Setup" | "Stopped" | "Running"];

// Mirrors the swing count shared from game.rs.
const SwingCount = {
  read(): number {
    return wasm()?.game_swing_count?.() ?? 0;
  },
};

function readSnapshot(): Snapshot | null {
  const api = wasm();
  const length = api?.game_length?.();
  const angle = api?.game_angle_deg?.();
  const time = api?.game_elapsed?.();
  const swings = SwingCount.read();
  if (
    length === undefined ||
    angle === undefined ||
    time === undefined ||
    ![length, angle, time].every((value) => Number.isFinite(value) && value > 0) ||
    !Number.isInteger(swings) ||
    swings < 1
  ) {
    return null;
  }
  return { length, angle, swings, time };
}

const STORAGE_KEYS = {
  introRead: "pendulum.introRead",
  view: "pendulum.view",
  rows: "pendulum.rows",
} as const;

type View = "experiment" | "analysis";

function readStorage(storage: Storage, key: string): string | null {
  try {
    return storage.getItem(key);
  } catch {
    return null;
  }
}

function writeStorage(storage: Storage, key: string, value: string): void {
  try {
    storage.setItem(key, value);
  } catch {
    // Storage can be unavailable in private browsing; state simply stays in memory.
  }
}

function readSession(key: string): string | null {
  return readStorage(window.sessionStorage, key);
}

function writeSession(key: string, value: string): void {
  writeStorage(window.sessionStorage, key, value);
}

function readStoredRows(): Row[] {
  return parseStoredRows(readStorage(window.localStorage, STORAGE_KEYS.rows));
}

function writeRows(rows: readonly Row[]): void {
  writeStorage(window.localStorage, STORAGE_KEYS.rows, JSON.stringify(rows));
}

function clearStorage(): void {
  for (const key of Object.values(STORAGE_KEYS)) {
    try {
      window.sessionStorage.removeItem(key);
      window.localStorage.removeItem(key);
    } catch {
      // If storage is unavailable there is nothing persistent to clear.
    }
  }
}

function readView(): View | null {
  const view = readSession(STORAGE_KEYS.view);
  return view === "experiment" || view === "analysis" ? view : null;
}

function whenGameReady(callback: () => void): void {
  const check = (): void => {
    if (wasm()?.game_state) {
      window.requestAnimationFrame(callback);
      return;
    }
    window.requestAnimationFrame(check);
  };
  window.requestAnimationFrame(check);
}

function startIntro(canvas: HTMLCanvasElement, onReady: () => void): void {
  const dialog = required<HTMLDialogElement>("intro");
  const next = required<HTMLButtonElement>("intro-next");
  const panels = Array.from(document.querySelectorAll<HTMLElement>(".intro-step"));
  if (panels.length === 0) {
    onReady();
    return;
  }

  if (readSession(STORAGE_KEYS.introRead) === "true") {
    if (dialog.open) dialog.close();
    canvas.focus();
    onReady();
    return;
  }

  let current = 0;
  const render = (): void => {
    panels.forEach((panel, i) => {
      panel.hidden = i !== current;
    });
    next.textContent = current === panels.length - 1 ? "Start" : "Next";
  };

  next.addEventListener("click", () => {
    if (current < panels.length - 1) {
      current += 1;
      render();
      return;
    }
    writeSession(STORAGE_KEYS.introRead, "true");
    dialog.close();
    canvas.focus();
    onReady();
  });

  // The sequence runs before the game; Escape must not skip it.
  dialog.addEventListener("cancel", (event) => event.preventDefault());

  render();
  // SSR renders the dialog with `open`; reopen as modal to trap focus.
  if (dialog.open) dialog.close();
  dialog.showModal();
}

function start(): void {
  void startAlgebra().catch((error) => console.error("Aljabar failed to start", error));
  const wasmPath = "experiment.wasm";
  const canvas = required<HTMLCanvasElement>("glcanvas");
  const toggleButton = required<HTMLButtonElement>("toggle-run");
  const checkButton = required<HTMLButtonElement>("check-data");
  const recordDialog = required<HTMLDialogElement>("record-dialog");
  const dataSidebar = required<HTMLElement>("data-sidebar");
  const editDialog = required<HTMLDialogElement>("edit-dialog");
  const editForm = required<HTMLFormElement>("edit-form");
  const editPeriod = required<HTMLSpanElement>("edit-period");
  const editDeleteButton = required<HTMLButtonElement>("edit-delete");
  const editCancelButton = required<HTMLButtonElement>("edit-cancel");
  const table = required<HTMLTableElement>("measurements-table");
  const tbody = required<HTMLTableSectionElement>("measurements-body");
  const emptyText = required<HTMLParagraphElement>("data-empty");
  const tableWrap = table.parentElement as HTMLElement;
  const clearButton = required<HTMLButtonElement>("clear-data");
  const resetButton = required<HTMLButtonElement>("reset-app");
  const tableStatus = required<HTMLParagraphElement>("table-status");
  const shell = document.querySelector<HTMLElement>(".shell")!;
  const analysisView = required<HTMLElement>("analysis-view");
  const analysisTitle = required<HTMLHeadingElement>("analysis-title");
  const analysisBack = required<HTMLButtonElement>("analysis-back");
  const openAnalysisButton = required<HTMLButtonElement>("open-analysis");
  const analysisChart = required<HTMLCanvasElement>("analysis-chart");
  const analysisMessage = required<HTMLParagraphElement>("analysis-message");
  const slopeValue = required<HTMLInputElement>("slope-value");
  const interceptValue = required<HTMLInputElement>("intercept-value");
  const equation = required<HTMLElement>("line-equation");
  const pointStatus = required<HTMLParagraphElement>("point-status");
  const xAxisSelect = required<HTMLSelectElement>("x-axis");
  const yAxisSelect = required<HTMLSelectElement>("y-axis");
  const xTransformSelect = required<HTMLSelectElement>("x-transform");
  const yTransformSelect = required<HTMLSelectElement>("y-transform");
  const lineDetails = required<HTMLDetailsElement>("line-details");
  const mobileAnalysis = window.matchMedia("(max-width: 720px)");
  const axisPanel = required<HTMLElement>("axis-panel");
  const axisPanelTitle = required<HTMLHeadingElement>("axis-panel-title");
  const axisDoneButton = required<HTMLButtonElement>("axis-done");
  const xAxisToggle = required<HTMLButtonElement>("x-axis-toggle");
  const yAxisToggle = required<HTMLButtonElement>("y-axis-toggle");
  const xAxisSummary = required<HTMLSpanElement>("x-axis-summary");
  const yAxisSummary = required<HTMLSpanElement>("y-axis-summary");

  const rows: Row[] = readStoredRows();
  const rowElements = new Map<number, HTMLTableRowElement>();
  let nextRunId = rows.reduce((max, row) => Math.max(max, row.id), 0) + 1;
  let sort: Sort | null = null;
  let pendingSnapshot: Snapshot | null = null;
  let resumeAfterData = false;
  let editingRowId: number | null = null;
  let editDraft: Row | null = null;
  let editReturnFocus: HTMLElement | null = null;
  let editOutcome: "saved" | "deleted" | "cancelled" = "cancelled";

  const SLOPE_MIN = 0;
  const SLOPE_MAX = 5;
  const INTERCEPT_MIN = -5;
  const INTERCEPT_MAX = 5;
  const CONTROL_STEP = 0.01;
  const POINT_HINTS = {
    mobile: "Click two points to draw. Expand control to refine",
    desktop: "Click two points to draw. Use control to refine",
  } as const;

  function defaultPointHint(): string {
    return mobileAnalysis.matches ? POINT_HINTS.mobile : POINT_HINTS.desktop;
  }

  let slope = 1;
  let intercept = 0;
  let xAxis: AxisKey = "length";
  let yAxis: AxisKey = "period";
  let xTransform: Transform = { ...DEFAULT_TRANSFORM };
  let yTransform: Transform = { ...DEFAULT_TRANSFORM };
  let activeAxis: "x" | "y" | null = null;
  let chartSession: CanvasSession | null = null;
  let chartSessionPromise: Promise<CanvasSession> | null = null;
  let lineDomain: number[] = [];
  let lineY: ObservableSeries | null = null;
  let chartToken = 0;
  let currentPoints: PlotPoint[] = [];
  let hitSeriesPoints: PlotPoint[][] = [];
  let selectedIds: number[] = [];

  function syncCounter(input: HTMLInputElement, value: number, min: number, max: number): void {
    input.value = value.toFixed(2);
    input.min = String(Math.min(min, Math.floor(value)));
    input.max = String(Math.max(max, Math.ceil(value)));
  }

  function syncLine(): void {
    equation.textContent = formatEquation(slope, intercept);
    syncCounter(slopeValue, slope, SLOPE_MIN, SLOPE_MAX);
    syncCounter(interceptValue, intercept, INTERCEPT_MIN, INTERCEPT_MAX);
    lineY?.replace(lineYValues(lineDomain, slope, intercept));
    chartSession?.render();
  }

  function setSlope(value: number): void {
    if (!Number.isFinite(value)) return;
    slope = Number(value.toFixed(4));
    syncLine();
  }

  function setIntercept(value: number): void {
    if (!Number.isFinite(value)) return;
    intercept = Number(value.toFixed(4));
    syncLine();
  }

  function wireCounter(
    input: HTMLInputElement,
    up: HTMLButtonElement,
    down: HTMLButtonElement,
    getValue: () => number,
    setValue: (value: number) => void,
    min: number,
    max: number,
    step: number,
  ): void {
    up.addEventListener("click", () => setValue(getValue() + step));
    down.addEventListener("click", () => setValue(getValue() - step));
    input.addEventListener("change", () => {
      const text = input.value.trim();
      const value = Number(text);
      if (text === "" || !Number.isFinite(value)) {
        syncCounter(input, getValue(), min, max);
        return;
      }
      setValue(value);
    });
    input.addEventListener("keydown", (event) => {
      let next: number | null = null;
      switch (event.key) {
        case "ArrowRight":
        case "ArrowUp":
          next = getValue() + step;
          break;
        case "ArrowLeft":
        case "ArrowDown":
          next = getValue() - step;
          break;
        case "PageUp":
          next = getValue() + step * 10;
          break;
        case "PageDown":
          next = getValue() - step * 10;
          break;
        case "Home":
          next = min;
          break;
        case "End":
          next = max;
          break;
      }
      if (next === null) return;
      event.preventDefault();
      setValue(next);
    });
  }

  wireCounter(
    slopeValue,
    required<HTMLButtonElement>("slope-up"),
    required<HTMLButtonElement>("slope-down"),
    () => slope,
    setSlope,
    SLOPE_MIN,
    SLOPE_MAX,
    CONTROL_STEP,
  );
  wireCounter(
    interceptValue,
    required<HTMLButtonElement>("intercept-up"),
    required<HTMLButtonElement>("intercept-down"),
    () => intercept,
    setIntercept,
    INTERCEPT_MIN,
    INTERCEPT_MAX,
    CONTROL_STEP,
  );

  function axisTransform(axis: "x" | "y"): Transform {
    return axis === "x" ? xTransform : yTransform;
  }

  function setActiveAxis(axis: "x" | "y" | null): void {
    activeAxis = axis;
    axisPanel.dataset.activeAxis = axis ?? "";
    axisPanelTitle.textContent =
      axis === "x" ? "X axis" : axis === "y" ? "Y axis" : "Axis settings";
    analysisView.classList.toggle("axis-panel-open", axis !== null);
    xAxisToggle.setAttribute("aria-expanded", String(axis === "x"));
    yAxisToggle.setAttribute("aria-expanded", String(axis === "y"));
  }

  function closeAxisPanel(returnFocus: boolean): void {
    const axis = activeAxis;
    if (!axis) return;
    setActiveAxis(null);
    if (returnFocus) (axis === "x" ? xAxisToggle : yAxisToggle).focus();
  }

  function syncAxisControls(): void {
    xAxisSelect.value = xAxis;
    yAxisSelect.value = yAxis;
    for (const axis of ["x", "y"] as const) {
      const transform = axisTransform(axis);
      const bounds = TRANSFORM_BOUNDS[transform.kind];
      const select = axis === "x" ? xTransformSelect : yTransformSelect;
      select.value = transform.kind;
      const nInput = required<HTMLInputElement>(`${axis}-transform-n`);
      nInput.value = String(transform.n);
      nInput.min = String(bounds.min);
      nInput.max = String(bounds.max);
    }
    const xLabel = axisTransformLabel(xAxis, xTransform);
    const yLabel = axisTransformLabel(yAxis, yTransform);
    xAxisSummary.textContent = xLabel;
    yAxisSummary.textContent = yLabel;
    required<HTMLElement>("x-axis-preview").textContent = xLabel;
    required<HTMLElement>("y-axis-preview").textContent = yLabel;
  }

  function applyAxisChange(): void {
    syncAxisControls();
    const points = plotPoints(rows, xAxis, yAxis, xTransform, yTransform);
    if (selectedIds.length === 2) {
      const first = points.find((point) => point.id === selectedIds[0]);
      const second = points.find((point) => point.id === selectedIds[1]);
      const line = first && second ? lineThroughPoints(first, second) : null;
      if (!line) {
        setPointStatus(
          "Those points share the same X value; choose two points with different X values.",
        );
      } else {
        slope = line.slope;
        intercept = line.intercept;
        setPointStatus("Line drawn through the two selected points.");
      }
    }
    syncLine();
    void renderChart();
  }

  function setAxisTransform(axis: "x" | "y", kind: TransformKind, value: number): void {
    const next = normalizeTransform(kind, value);
    if (axis === "x") xTransform = next;
    else yTransform = next;
    applyAxisChange();
  }

  for (const axis of ["x", "y"] as const) {
    const select = axis === "x" ? xTransformSelect : yTransformSelect;
    select.addEventListener("change", () => {
      const kind = select.value as TransformKind;
      if (!TRANSFORMS.includes(kind)) return;
      setAxisTransform(axis, kind, axisTransform(axis).n);
    });
    const input = required<HTMLInputElement>(`${axis}-transform-n`);
    const step = (delta: number): void => {
      setAxisTransform(axis, axisTransform(axis).kind, axisTransform(axis).n + delta);
    };
    required<HTMLButtonElement>(`${axis}-transform-n-up`).addEventListener("click", () =>
      step(1),
    );
    required<HTMLButtonElement>(`${axis}-transform-n-down`).addEventListener("click", () =>
      step(-1),
    );
    input.addEventListener("change", () => {
      const text = input.value.trim();
      const value = Number(text);
      if (text === "" || !Number.isFinite(value)) {
        syncAxisControls();
        return;
      }
      setAxisTransform(axis, axisTransform(axis).kind, value);
    });
    input.addEventListener("keydown", (event) => {
      const transform = axisTransform(axis);
      let next: number | null = null;
      switch (event.key) {
        case "ArrowRight":
        case "ArrowUp":
          next = transform.n + 1;
          break;
        case "ArrowLeft":
        case "ArrowDown":
          next = transform.n - 1;
          break;
        case "Home":
          next = TRANSFORM_BOUNDS[transform.kind].min;
          break;
        case "End":
          next = TRANSFORM_BOUNDS[transform.kind].max;
          break;
      }
      if (next === null) return;
      event.preventDefault();
      setAxisTransform(axis, transform.kind, next);
    });
  }

  xAxisSelect.addEventListener("change", () => {
    const next = xAxisSelect.value as AxisKey;
    if (next === yAxis) yAxis = xAxis;
    xAxis = next;
    applyAxisChange();
  });
  yAxisSelect.addEventListener("change", () => {
    const next = yAxisSelect.value as AxisKey;
    if (next === xAxis) xAxis = yAxis;
    yAxis = next;
    applyAxisChange();
  });

  mobileAnalysis.addEventListener("change", () => {
    if (
      pointStatus.textContent === POINT_HINTS.mobile ||
      pointStatus.textContent === POINT_HINTS.desktop
    ) {
      setPointStatus(defaultPointHint());
    }
    if (!analysisView.hidden) lineDetails.open = !mobileAnalysis.matches;
  });
  xAxisToggle.addEventListener("click", () => {
    setActiveAxis(activeAxis === "x" ? null : "x");
  });
  yAxisToggle.addEventListener("click", () => {
    setActiveAxis(activeAxis === "y" ? null : "y");
  });
  axisDoneButton.addEventListener("click", () => {
    closeAxisPanel(true);
  });
  analysisView.addEventListener("keydown", (event) => {
    if (event.key !== "Escape" || activeAxis === null) return;
    event.preventDefault();
    closeAxisPanel(true);
  });

  function setPointStatus(message: string): void {
    pointStatus.textContent = message;
  }

  function togglePoint(id: number): void {
    const index = selectedIds.indexOf(id);
    if (index === -1) {
      selectedIds.push(id);
      if (selectedIds.length > 2) selectedIds.shift();
    } else {
      selectedIds.splice(index, 1);
    }

    if (selectedIds.length === 2) {
      const first = currentPoints.find((point) => point.id === selectedIds[0]);
      const second = currentPoints.find((point) => point.id === selectedIds[1]);
      const line = first && second ? lineThroughPoints(first, second) : null;
      if (!line) {
        setPointStatus(
          "Those points share the same X value; choose two points with different X values.",
        );
      } else {
        slope = line.slope;
        intercept = line.intercept;
        syncLine();
        setPointStatus("Line drawn through the two selected points.");
      }
    } else if (selectedIds.length === 1) {
      setPointStatus("Select one more point to draw a line.");
    } else {
      setPointStatus(defaultPointHint());
    }
    void renderChart(true);
  }

  function ensureChartSession(): Promise<CanvasSession> {
    if (chartSession) return Promise.resolve(chartSession);
    if (!chartSessionPromise) {
      chartSessionPromise = createCanvasSession(analysisChart, {
        autoResize: true,
        bindInput: false,
      }).then(
        (session) => {
          chartSession = session;
          return session;
        },
        (error) => {
          chartSessionPromise = null;
          throw error;
        },
      );
    }
    return chartSessionPromise;
  }

  async function renderChart(quiet = false): Promise<void> {
    const token = ++chartToken;
    const points = plotPoints(rows, xAxis, yAxis, xTransform, yTransform);
    const xLabel = axisTransformLabel(xAxis, xTransform);
    const yLabel = axisTransformLabel(yAxis, yTransform);
    const previousSelectionCount = selectedIds.length;
    selectedIds = selectedIds.filter((id) => points.some((point) => point.id === id));
    if (selectedIds.length > 2) selectedIds = selectedIds.slice(-2);
    if (selectedIds.length !== previousSelectionCount) {
      if (selectedIds.length === 0) setPointStatus(defaultPointHint());
      else if (selectedIds.length === 1) setPointStatus("Select one more point to draw a line.");
    }
    currentPoints = points;

    if (points.length === 0) {
      chartSession?.detach();
      hitSeriesPoints = [];
      lineDomain = [];
      lineY = null;
      analysisChart.hidden = true;
      analysisMessage.hidden = false;
      analysisMessage.textContent =
        rows.length === 0
          ? "No measurements to plot yet."
          : "No runs with valid values for these axes to plot.";
      return;
    }

    if (!quiet || !chartSession) {
      analysisChart.hidden = false;
      analysisMessage.hidden = false;
      analysisMessage.textContent = "Loading chart…";
    }
    try {
      const session = await ensureChartSession();
      if (token !== chartToken || analysisView.hidden) return;
      session.resize();

      lineDomain = lineXDomain(points.map((point) => point.x));
      const lineX = createObservable(lineDomain);
      lineY = createObservable(lineYValues(lineDomain, slope, intercept));
      const selectedPoints = points.filter((point) => selectedIds.includes(point.id));
      analysisChart.setAttribute(
        "aria-label",
        `Scatter plot of ${yLabel} against ${xLabel} with the line y = mx + c`,
      );
      const plot = createPlot()
        .theme("dark")
        .title(`${yLabel} vs ${xLabel}`)
        .setXLabel(xLabel)
        .setYLabel(yLabel)
        .grid(true)
        .scatter({
          x: points.map((point) => point.x),
          y: points.map((point) => point.y),
          style: { label: "Measurements", color: "#ffd14f", marker: "circle", markerSize: 7 },
        });
      if (selectedPoints.length > 0) {
        plot.scatter({
          x: selectedPoints.map((point) => point.x),
          y: selectedPoints.map((point) => point.y),
          style: { label: "Selected", color: "#ffffff", marker: "diamond", markerSize: 11 },
        });
      }
      plot.line({
        x: lineX,
        y: lineY,
        style: { label: "y = mx + c", color: "#6bd3ff", width: 2, linestyle: "dashed" },
      });
      hitSeriesPoints = selectedPoints.length > 0 ? [points, selectedPoints] : [points];

      await session.setPlot(plot);
      if (token !== chartToken || analysisView.hidden) return;
      session.render();
      analysisMessage.hidden = true;
    } catch (error) {
      if (token !== chartToken) return;
      console.error(error);
      hitSeriesPoints = [];
      lineDomain = [];
      lineY = null;
      analysisChart.hidden = true;
      analysisMessage.hidden = false;
      analysisMessage.textContent = "Could not render the chart.";
    }
  }

  function announce(message: string): void {
    tableStatus.textContent = message;
  }

  function syncMainButton(): void {
    const state = PlayState.read();
    const running = state === PlayState.Running;
    const canRecord = state !== PlayState.Setup && SwingCount.read() > 0;
    toggleButton.disabled = state === PlayState.Setup;
    toggleButton.textContent = canRecord ? "Record" : running ? "Stop" : "Start";
    if (canRecord) {
      toggleButton.removeAttribute("aria-pressed");
    } else {
      toggleButton.setAttribute("aria-pressed", String(running));
    }
  }

  function syncRow(rowElement: HTMLTableRowElement, row: Row): void {
    for (const field of FIELDS) {
      rowElement.querySelector<HTMLTableCellElement>(`td[data-cell="${field}"]`)!.textContent =
        row[field];
    }
    const value = period(row);
    rowElement.querySelector<HTMLTableCellElement>(".period")!.textContent =
      value === null ? "—" : formatCell(value);
  }

  function createRowElement(row: Row): HTMLTableRowElement {
    const rowElement = document.createElement("tr");
    rowElement.dataset.id = String(row.id);

    const runCell = document.createElement("th");
    runCell.scope = "row";
    runCell.textContent = String(row.id);
    rowElement.append(runCell);

    for (const field of FIELDS) {
      const cell = document.createElement("td");
      cell.dataset.cell = field;
      rowElement.append(cell);
    }

    const periodCell = document.createElement("td");
    periodCell.className = "period";
    rowElement.append(periodCell);

    const actions = document.createElement("td");
    const editButton = document.createElement("button");
    editButton.type = "button";
    editButton.dataset.action = "edit";
    editButton.textContent = "Edit";
    editButton.setAttribute("aria-label", `Edit run ${row.id}`);
    actions.append(editButton);
    rowElement.append(actions);

    syncRow(rowElement, row);
    return rowElement;
  }

  function layoutRows(): void {
    for (const row of sortRows(rows, sort)) {
      const rowElement = rowElements.get(row.id);
      if (rowElement) tbody.append(rowElement);
    }
  }

  function refreshTable(): void {
    const hasRows = rows.length > 0;
    emptyText.hidden = hasRows;
    tableWrap.hidden = !hasRows;
    clearButton.disabled = !hasRows;
    layoutRows();
  }

  function syncEditDialog(): void {
    if (!editDraft) return;
    for (const field of FIELDS) {
      const input = required<HTMLInputElement>(`edit-${field}`);
      const error = required<HTMLParagraphElement>(`edit-${field}-error`);
      const message = fieldError(editDraft, field);
      if (message) {
        input.setAttribute("aria-invalid", "true");
        input.setAttribute("aria-describedby", error.id);
        error.textContent = message;
        error.hidden = false;
      } else {
        input.removeAttribute("aria-invalid");
        input.removeAttribute("aria-describedby");
        error.textContent = "";
        error.hidden = true;
      }
    }
    const value = period(editDraft);
    editPeriod.textContent = value === null ? "—" : `${formatCell(value)} s`;
  }

  function openEditDialog(rowElement: HTMLTableRowElement, row: Row): void {
    if (editDialog.open) return;
    editingRowId = row.id;
    editDraft = { ...row };
    editReturnFocus =
      rowElement.querySelector<HTMLButtonElement>('button[data-action="edit"]');
    editOutcome = "cancelled";
    for (const field of FIELDS) {
      required<HTMLInputElement>(`edit-${field}`).value = editDraft[field];
    }
    syncEditDialog();
    editDialog.showModal();
    required<HTMLInputElement>("edit-length").focus();
  }

  function openRecordDialog(): void {
    if (recordDialog.open) return;
    const snapshot = readSnapshot();
    if (!snapshot) {
      syncMainButton();
      return;
    }
    wasm()?.set_running?.(0);
    pendingSnapshot = snapshot;
    required("record-length").textContent = `${formatCell(snapshot.length)} m`;
    required("record-angle").textContent = `${formatCell(snapshot.angle)}°`;
    required("record-swings").textContent = String(snapshot.swings);
    required("record-time").textContent = `${formatCell(snapshot.time)} s`;
    required("record-period").textContent = `${formatCell(snapshot.time / snapshot.swings)} s`;
    recordDialog.showModal();
    syncMainButton();
  }

  toggleButton.addEventListener("click", () => {
    const state = PlayState.read();
    if (state === PlayState.Setup) return;
    if (SwingCount.read() > 0) {
      openRecordDialog();
      return;
    }
    wasm()?.set_running?.(state === PlayState.Running ? 0 : 1);
    syncMainButton();
    canvas.focus();
  });

  recordDialog.addEventListener("close", () => {
    const accepted = recordDialog.returnValue === "accept";
    recordDialog.returnValue = "";
    const snapshot = pendingSnapshot;
    pendingSnapshot = null;

    if (accepted && snapshot) {
      const row = createRow(nextRunId++, snapshot);
      rows.push(row);
      rowElements.set(row.id, createRowElement(row));
      writeRows(rows);
      refreshTable();
      announce(`Run ${row.id} recorded. ${rows.length} ${rows.length === 1 ? "run" : "runs"} in table.`);
      wasm()?.rearm_run?.();
    } else {
      wasm()?.set_running?.(1);
    }
    canvas.focus();
    syncMainButton();
  });

  function setSidebarOpen(open: boolean): void {
    dataSidebar.hidden = !open;
    checkButton.setAttribute("aria-expanded", String(open));
  }

  checkButton.addEventListener("click", () => {
    setSidebarOpen(dataSidebar.hidden);
  });

  required<HTMLButtonElement>("data-close").addEventListener("click", () => {
    setSidebarOpen(false);
    checkButton.focus();
  });

  function openAnalysis(): void {
    resumeAfterData = PlayState.read() === PlayState.Running;
    if (resumeAfterData) wasm()?.set_running?.(0);
    setSidebarOpen(false);
    setActiveAxis(null);
    lineDetails.open = !mobileAnalysis.matches;
    analysisView.hidden = false;
    shell.hidden = true;
    writeSession(STORAGE_KEYS.view, "analysis");
    analysisTitle.focus();
    void renderChart();
  }

  function closeAnalysis(): void {
    setActiveAxis(null);
    chartToken += 1;
    chartSession?.detach();
    hitSeriesPoints = [];
    lineDomain = [];
    lineY = null;
    analysisView.hidden = true;
    shell.hidden = false;
    writeSession(STORAGE_KEYS.view, "experiment");
    if (resumeAfterData) {
      resumeAfterData = false;
      wasm()?.set_running?.(1);
    }
    canvas.focus();
    syncMainButton();
  }

  openAnalysisButton.addEventListener("click", openAnalysis);
  analysisBack.addEventListener("click", closeAnalysis);

  analysisChart.addEventListener("click", (event) => {
    if (!chartSession || analysisChart.hidden) return;
    const rect = analysisChart.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) return;
    const x = ((event.clientX - rect.left) * analysisChart.width) / rect.width;
    const y = ((event.clientY - rect.top) * analysisChart.height) / rect.height;
    const hit = chartSession.hitAt(x, y);
    const point = hit ? hitSeriesPoints[hit.seriesIndex]?.[hit.pointIndex] : undefined;
    if (point) togglePoint(point.id);
  });

  for (const button of table.querySelectorAll<HTMLButtonElement>("button[data-sort]")) {
    button.addEventListener("click", () => {
      const key = button.dataset.sort as SortKey;
      sort = nextSort(sort, key);
      for (const header of table.querySelectorAll<HTMLTableCellElement>("th[data-key]")) {
        if (header.dataset.key === sort.key) {
          header.setAttribute("aria-sort", sort.direction);
        } else {
          header.removeAttribute("aria-sort");
        }
      }
      layoutRows();
      announce(
        `Sorted by ${button.textContent?.trim()}, ${sort.direction}, ${rows.length} ${rows.length === 1 ? "row" : "rows"}.`,
      );
    });
  }

  tbody.addEventListener("click", (event) => {
    const button = (event.target as Element).closest<HTMLButtonElement>(
      'button[data-action="edit"]',
    );
    const rowElement = button?.closest<HTMLTableRowElement>("tr");
    if (!button || !rowElement) return;
    const row = rows.find((candidate) => candidate.id === Number(rowElement.dataset.id));
    if (row) openEditDialog(rowElement, row);
  });

  editForm.addEventListener("input", (event) => {
    const input = (event.target as HTMLElement).closest<HTMLInputElement>("input[data-field]");
    const field = input?.dataset.field as Field | undefined;
    if (!input || !editDraft || !field || !FIELDS.includes(field)) return;
    editDraft[field] = input.value;
    syncEditDialog();
  });

  editForm.addEventListener("submit", (event) => {
    event.preventDefault();
    const draft = editDraft;
    if (!draft || editingRowId === null) return;
    syncEditDialog();
    const invalid = FIELDS.find((field) => fieldError(draft, field));
    if (invalid) {
      required<HTMLInputElement>(`edit-${invalid}`).focus();
      return;
    }
    const row = rows.find((candidate) => candidate.id === editingRowId);
    if (!row) {
      editDialog.close();
      return;
    }
    for (const field of FIELDS) row[field] = draft[field];
    writeRows(rows);
    const rowElement = rowElements.get(row.id);
    if (rowElement) syncRow(rowElement, row);
    editOutcome = "saved";
    layoutRows();
    editDialog.close();
  });

  editDeleteButton.addEventListener("click", () => {
    if (editingRowId === null) return;
    const rowElement = rowElements.get(editingRowId);
    const neighbor =
      rowElement?.nextElementSibling ?? rowElement?.previousElementSibling ?? null;
    editReturnFocus =
      neighbor?.querySelector<HTMLButtonElement>('button[data-action="edit"]') ??
      required<HTMLButtonElement>("data-close");
    const index = rows.findIndex((row) => row.id === editingRowId);
    if (index === -1) {
      editDialog.close();
      return;
    }
    const [removed] = rows.splice(index, 1);
    writeRows(rows);
    rowElements.delete(removed.id);
    rowElement?.remove();
    refreshTable();
    editOutcome = "deleted";
    editDialog.close();
  });

  editCancelButton.addEventListener("click", () => {
    editDialog.close();
  });

  editDialog.addEventListener("close", () => {
    const outcome = editOutcome;
    const rowId = editingRowId;
    const focusTarget = editReturnFocus;
    editingRowId = null;
    editDraft = null;
    editReturnFocus = null;
    editOutcome = "cancelled";
    focusTarget?.focus();
    if (outcome === "saved" && rowId !== null) announce(`Run ${rowId} updated.`);
    if (outcome === "deleted" && rowId !== null) announce(`Run ${rowId} deleted.`);
  });

  clearButton.addEventListener("click", () => {
    if (rows.length === 0) return;
    if (!window.confirm("Clear all recorded measurements?")) return;
    const count = rows.length;
    rows.length = 0;
    writeRows(rows);
    rowElements.clear();
    tbody.replaceChildren();
    refreshTable();
    announce(`Cleared ${count} ${count === 1 ? "measurement" : "measurements"}.`);
  });

  resetButton.addEventListener("click", () => {
    if (
      !window.confirm(
        "Reset everything? This clears all measurements and returns to the start.",
      )
    ) {
      return;
    }
    clearStorage();
    window.location.reload();
  });

  if (__DEBUG__) {
    const debugStyle = document.createElement("style");
    debugStyle.textContent = `
#debug-open { background: #1c2129; color: #eee; border: 1px solid #464e5a; border-radius: 4px; padding: 0.4rem 0.9rem; min-block-size: 2.25rem; font: inherit; cursor: pointer; white-space: nowrap; }
#debug-open:hover { border-color: #ffd14f; }
#debug-open:focus-visible { outline: 2px solid #ffd14f; outline-offset: 2px; }
#debug-dialog .debug-note { margin: 0 0 0.75rem; max-inline-size: 24rem; color: #a0aab8; }
#debug-dialog .debug-option { display: flex; align-items: center; gap: 0.5rem; font-size: 0.9rem; }
`;
    document.head.append(debugStyle);

    const footer = dataSidebar.querySelector<HTMLElement>(".data-footer")!;
    const debugButton = document.createElement("button");
    debugButton.id = "debug-open";
    debugButton.type = "button";
    debugButton.textContent = "Debug";
    footer.prepend(debugButton);

    const debugDialog = document.createElement("dialog");
    debugDialog.id = "debug-dialog";
    debugDialog.setAttribute("aria-labelledby", "debug-title");
    debugDialog.innerHTML = `
      <h1 id="debug-title">Debug</h1>
      <p class="debug-note">Place all equipment on the canvas, or prepopulate 30 measurements with different pendulum lengths.</p>
      <label class="debug-option">
        <input id="debug-replace" type="checkbox" checked />
        Replace existing measurements
      </label>
      <div class="dialog-actions">
        <button id="debug-setup" type="button">Complete setup</button>
        <button id="debug-apply" type="button" value="accept">Prepopulate 30 runs</button>
        <button id="debug-cancel" type="button">Cancel</button>
      </div>
    `;
    document.body.append(debugDialog);

    const debugReplace = debugDialog.querySelector<HTMLInputElement>("#debug-replace")!;
    const debugApply = debugDialog.querySelector<HTMLButtonElement>("#debug-apply")!;
    const debugSetup = debugDialog.querySelector<HTMLButtonElement>("#debug-setup")!;
    const debugCancel = debugDialog.querySelector<HTMLButtonElement>("#debug-cancel")!;

    debugButton.addEventListener("click", () => {
      if (!debugDialog.open) debugDialog.showModal();
    });
    debugCancel.addEventListener("click", () => {
      debugDialog.close();
      debugButton.focus();
    });
    debugSetup.addEventListener("click", () => {
      resumeAfterData = false;
      wasm()?.game_complete_setup?.();
      announce("Complete setup placed on the canvas.");
      debugDialog.close();
      debugButton.focus();
      syncMainButton();
    });
    debugApply.addEventListener("click", () => {
      const replace = debugReplace.checked;
      if (
        replace &&
        rows.length > 0 &&
        !window.confirm("Replace existing measurements with 30 debug runs?")
      ) {
        return;
      }
      if (replace) {
        rows.length = 0;
        rowElements.clear();
        tbody.replaceChildren();
        nextRunId = 1;
      }
      const count = 30;
      const swings = 10;
      for (let index = 0; index < count; index += 1) {
        const length = 0.2 + (1.8 * index) / (count - 1);
        const period =
          2 * Math.PI * Math.sqrt(length / 9.81) * (1 + 0.015 * Math.sin(index * 1.7));
        const time = Number((period * swings).toFixed(3));
        const row = createRow(nextRunId++, { length, angle: 30, swings, time });
        rows.push(row);
        rowElements.set(row.id, createRowElement(row));
      }
      writeRows(rows);
      refreshTable();
      announce(
        `Prepopulated ${count} debug runs. ${rows.length} ${rows.length === 1 ? "run" : "runs"} in table.`,
      );
      debugDialog.close();
      debugButton.focus();
    });
  }

  for (const row of rows) rowElements.set(row.id, createRowElement(row));
  refreshTable();
  syncAxisControls();
  syncLine();
  setPointStatus(defaultPointHint());

  // Keep the button in sync with Space/R and swing counts handled inside the game loop.
  window.setInterval(syncMainButton, 100);
  syncMainButton();

  startIntro(canvas, () => {
    if (readView() === "analysis") whenGameReady(openAnalysis);
  });

  if (document.getElementById("mq-bundle")) {
    load(wasmPath);
    return;
  }
  const script = document.createElement("script");
  script.id = "mq-bundle";
  script.src = "mq_js_bundle.js";
  script.onload = () => load(wasmPath);
  document.body.appendChild(script);
}

start();
