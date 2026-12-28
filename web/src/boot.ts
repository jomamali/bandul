import {
  createCanvasSession,
  createObservable,
  createPlot,
  type CanvasSession,
  type ObservableSeries,
} from "ruviz";
import {
  FIELDS,
  createRow,
  fieldError,
  formatCell,
  formatEquation,
  lineThroughPoints,
  lineXDomain,
  lineYValues,
  nextSort,
  period,
  plotPoints,
  poweredAxisLabel,
  sortRows,
  type AxisKey,
  type Field,
  type PlotPoint,
  type Row,
  type Snapshot,
  type Sort,
  type SortKey,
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

const FIELD_LABEL: Record<Field, string> = {
  length: "Length (m)",
  angle: "Angle (degrees)",
  swings: "Swings",
  time: "Time (seconds)",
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

function startIntro(canvas: HTMLCanvasElement): void {
  const dialog = required<HTMLDialogElement>("intro");
  const next = required<HTMLButtonElement>("intro-next");
  const panels = Array.from(document.querySelectorAll<HTMLElement>(".intro-step"));
  if (panels.length === 0) return;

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
    dialog.close();
    canvas.focus();
  });

  // The sequence runs before the game; Escape must not skip it.
  dialog.addEventListener("cancel", (event) => event.preventDefault());

  render();
  // SSR renders the dialog with `open`; reopen as modal to trap focus.
  if (dialog.open) dialog.close();
  dialog.showModal();
}

function start(): void {
  const wasmPath = "experiment.wasm";
  const canvas = required<HTMLCanvasElement>("glcanvas");
  const toggleButton = required<HTMLButtonElement>("toggle-run");
  const checkButton = required<HTMLButtonElement>("check-data");
  const recordDialog = required<HTMLDialogElement>("record-dialog");
  const dataDialog = required<HTMLDialogElement>("data-dialog");
  const table = required<HTMLTableElement>("measurements-table");
  const tbody = required<HTMLTableSectionElement>("measurements-body");
  const emptyText = required<HTMLParagraphElement>("data-empty");
  const tableWrap = table.parentElement as HTMLElement;
  const clearButton = required<HTMLButtonElement>("clear-data");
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
  const equation = required<HTMLParagraphElement>("line-equation");
  const pointStatus = required<HTMLParagraphElement>("point-status");
  const xAxisSelect = required<HTMLSelectElement>("x-axis");
  const yAxisSelect = required<HTMLSelectElement>("y-axis");
  const xPowerValue = required<HTMLInputElement>("x-power-value");
  const yPowerValue = required<HTMLInputElement>("y-power-value");

  const rows: Row[] = [];
  const rowElements = new Map<number, HTMLTableRowElement>();
  let nextRunId = 1;
  let sort: Sort | null = null;
  let pendingSnapshot: Snapshot | null = null;
  let resumeAfterData = false;

  const SLOPE_MIN = 0;
  const SLOPE_MAX = 5;
  const INTERCEPT_MIN = -5;
  const INTERCEPT_MAX = 5;
  const CONTROL_STEP = 0.05;
  const POWER_MIN = 0.5;
  const POWER_MAX = 4;
  const POWER_STEP = 0.5;
  const DEFAULT_POINT_HINT = "Click two points to draw line. Use control to refine";

  let slope = 1;
  let intercept = 0;
  let xAxis: AxisKey = "length";
  let yAxis: AxisKey = "period";
  let xPower = 1;
  let yPower = 1;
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

  function clampPower(value: number): number {
    if (!Number.isFinite(value)) return xPower;
    return Math.min(POWER_MAX, Math.max(POWER_MIN, Number(value.toFixed(2))));
  }

  function syncAxisControls(): void {
    xAxisSelect.value = xAxis;
    yAxisSelect.value = yAxis;
    syncCounter(xPowerValue, xPower, POWER_MIN, POWER_MAX);
    syncCounter(yPowerValue, yPower, POWER_MIN, POWER_MAX);
  }

  function applyAxisChange(): void {
    syncAxisControls();
    const points = plotPoints(rows, xAxis, yAxis, xPower, yPower);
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

  wireCounter(
    xPowerValue,
    required<HTMLButtonElement>("x-power-up"),
    required<HTMLButtonElement>("x-power-down"),
    () => xPower,
    (value) => {
      xPower = clampPower(value);
      applyAxisChange();
    },
    POWER_MIN,
    POWER_MAX,
    POWER_STEP,
  );
  wireCounter(
    yPowerValue,
    required<HTMLButtonElement>("y-power-up"),
    required<HTMLButtonElement>("y-power-down"),
    () => yPower,
    (value) => {
      yPower = clampPower(value);
      applyAxisChange();
    },
    POWER_MIN,
    POWER_MAX,
    POWER_STEP,
  );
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
      setPointStatus(DEFAULT_POINT_HINT);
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
    const points = plotPoints(rows, xAxis, yAxis, xPower, yPower);
    const xLabel = poweredAxisLabel(xAxis, xPower);
    const yLabel = poweredAxisLabel(yAxis, yPower);
    const previousSelectionCount = selectedIds.length;
    selectedIds = selectedIds.filter((id) => points.some((point) => point.id === id));
    if (selectedIds.length > 2) selectedIds = selectedIds.slice(-2);
    if (selectedIds.length !== previousSelectionCount) {
      if (selectedIds.length === 0) setPointStatus(DEFAULT_POINT_HINT);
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
      const input = rowElement.querySelector<HTMLInputElement>(`input[data-field="${field}"]`)!;
      const errorElement = rowElement.querySelector<HTMLParagraphElement>(
        `#row-${row.id}-${field}-error`,
      )!;
      const message = fieldError(row, field);
      if (message) {
        input.setAttribute("aria-invalid", "true");
        input.setAttribute("aria-describedby", errorElement.id);
        errorElement.textContent = message;
        errorElement.hidden = false;
      } else {
        input.removeAttribute("aria-invalid");
        input.removeAttribute("aria-describedby");
        errorElement.textContent = "";
        errorElement.hidden = true;
      }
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
      const input = document.createElement("input");
      input.type = "text";
      input.inputMode = field === "swings" ? "numeric" : "decimal";
      input.autocomplete = "off";
      input.dataset.field = field;
      input.value = row[field];
      input.setAttribute("aria-label", `${FIELD_LABEL[field]}, run ${row.id}`);
      const error = document.createElement("p");
      error.className = "cell-error";
      error.id = `row-${row.id}-${field}-error`;
      error.hidden = true;
      cell.append(input, error);
      rowElement.append(cell);
    }

    const periodCell = document.createElement("td");
    periodCell.className = "period";
    rowElement.append(periodCell);

    const actions = document.createElement("td");
    const deleteButton = document.createElement("button");
    deleteButton.type = "button";
    deleteButton.dataset.action = "delete";
    deleteButton.textContent = "Delete";
    deleteButton.setAttribute("aria-label", `Delete run ${row.id}`);
    actions.append(deleteButton);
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

  function openRecordDialog(): void {
    if (recordDialog.open || dataDialog.open) return;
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
      refreshTable();
      announce(`Run ${row.id} recorded. ${rows.length} ${rows.length === 1 ? "run" : "runs"} in table.`);
      wasm()?.rearm_run?.();
    } else {
      wasm()?.set_running?.(1);
    }
    canvas.focus();
    syncMainButton();
  });

  checkButton.addEventListener("click", () => {
    if (dataDialog.open) return;
    resumeAfterData = PlayState.read() === PlayState.Running;
    if (resumeAfterData) wasm()?.set_running?.(0);
    dataDialog.showModal();
    syncMainButton();
  });

  required<HTMLButtonElement>("data-close").addEventListener("click", () => {
    dataDialog.close();
  });

  dataDialog.addEventListener("close", () => {
    // Opening Analysis closes the panel without resuming the simulation.
    if (analysisView.hidden) {
      if (resumeAfterData) {
        resumeAfterData = false;
        wasm()?.set_running?.(1);
      }
      canvas.focus();
    }
    syncMainButton();
  });

  openAnalysisButton.addEventListener("click", () => {
    analysisView.hidden = false;
    shell.hidden = true;
    dataDialog.close();
    analysisTitle.focus();
    void renderChart();
  });

  analysisBack.addEventListener("click", () => {
    chartToken += 1;
    chartSession?.detach();
    hitSeriesPoints = [];
    lineDomain = [];
    lineY = null;
    analysisView.hidden = true;
    shell.hidden = false;
    if (resumeAfterData) {
      resumeAfterData = false;
      wasm()?.set_running?.(1);
    }
    canvas.focus();
    syncMainButton();
  });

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

  tbody.addEventListener("input", (event) => {
    const input = (event.target as HTMLElement).closest<HTMLInputElement>("input[data-field]");
    const rowElement = input?.closest<HTMLTableRowElement>("tr");
    if (!input || !rowElement) return;
    const row = rows.find((candidate) => candidate.id === Number(rowElement.dataset.id));
    if (!row) return;
    row[input.dataset.field as Field] = input.value;
    syncRow(rowElement, row);
  });

  tbody.addEventListener("click", (event) => {
    const button = (event.target as Element).closest<HTMLButtonElement>(
      'button[data-action="delete"]',
    );
    const rowElement = button?.closest<HTMLTableRowElement>("tr");
    if (!button || !rowElement) return;
    const index = rows.findIndex((row) => row.id === Number(rowElement.dataset.id));
    if (index === -1) return;
    const [removed] = rows.splice(index, 1);
    rowElements.delete(removed.id);
    rowElement.remove();
    refreshTable();
    announce(`Run ${removed.id} deleted.`);
  });

  clearButton.addEventListener("click", () => {
    if (rows.length === 0) return;
    if (!window.confirm("Clear all recorded measurements?")) return;
    const count = rows.length;
    rows.length = 0;
    rowElements.clear();
    tbody.replaceChildren();
    refreshTable();
    announce(`Cleared ${count} ${count === 1 ? "measurement" : "measurements"}.`);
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

    const footer = dataDialog.querySelector<HTMLElement>(".data-footer")!;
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
      refreshTable();
      announce(
        `Prepopulated ${count} debug runs. ${rows.length} ${rows.length === 1 ? "run" : "runs"} in table.`,
      );
      debugDialog.close();
      debugButton.focus();
    });
  }

  refreshTable();
  syncAxisControls();
  syncLine();

  // Keep the button in sync with Space/R and swing counts handled inside the game loop.
  window.setInterval(syncMainButton, 100);
  syncMainButton();

  startIntro(canvas);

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
