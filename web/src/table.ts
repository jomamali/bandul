export type Field = "length" | "angle" | "swings" | "time";
export type AxisKey = Field | "period";
export type SortKey = "id" | Field | "period";
export type SortDirection = "ascending" | "descending";
export type Sort = { key: SortKey; direction: SortDirection };

export type Row = { id: number } & Record<Field, string>;
export type Snapshot = { length: number; angle: number; swings: number; time: number };

export const FIELDS: readonly Field[] = ["length", "angle", "swings", "time"];
export const AXIS_KEYS: readonly AxisKey[] = ["length", "angle", "swings", "time", "period"];
export const AXES: Record<AxisKey, { label: string; unit: string }> = {
  length: { label: "Length", unit: "m" },
  angle: { label: "Angle", unit: "°" },
  swings: { label: "Swings", unit: "" },
  time: { label: "Time", unit: "s" },
  period: { label: "Period", unit: "s" },
};

function parsePositive(raw: string): number | null {
  const text = raw.trim();
  if (text === "") return null;
  const value = Number(text);
  return Number.isFinite(value) && value > 0 ? value : null;
}

function parseSwings(raw: string): number | null {
  const value = parsePositive(raw);
  return value !== null && Number.isInteger(value) ? value : null;
}

export function fieldValue(row: Row, field: Field): number | null {
  return field === "swings" ? parseSwings(row[field]) : parsePositive(row[field]);
}

export function fieldError(row: Row, field: Field): string | null {
  if (fieldValue(row, field) !== null) return null;
  return field === "swings" ? "Positive whole number required" : "Positive number required";
}

export function invalidFields(row: Row): Field[] {
  return FIELDS.filter((field) => fieldValue(row, field) === null);
}

export function period(row: Row): number | null {
  if (invalidFields(row).length > 0) return null;
  return fieldValue(row, "time")! / fieldValue(row, "swings")!;
}

export function axisValue(row: Row, key: AxisKey): number | null {
  return key === "period" ? period(row) : fieldValue(row, key);
}

export function formatCell(value: number): string {
  return String(Number(value.toFixed(3)));
}

export function createRow(id: number, snapshot: Snapshot): Row {
  return {
    id,
    length: formatCell(snapshot.length),
    angle: formatCell(snapshot.angle),
    swings: formatCell(snapshot.swings),
    time: formatCell(snapshot.time),
  };
}

/** Read persisted measurement rows, discarding malformed entries. */
export function parseStoredRows(raw: string | null): Row[] {
  if (!raw) return [];
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const seen = new Set<number>();
    const rows: Row[] = [];
    for (const item of parsed) {
      if (!item || typeof item !== "object") continue;
      const candidate = item as Record<string, unknown>;
      if (
        typeof candidate.id !== "number" ||
        !Number.isInteger(candidate.id) ||
        candidate.id < 1 ||
        seen.has(candidate.id) ||
        !FIELDS.every((field) => typeof candidate[field] === "string")
      ) {
        continue;
      }
      seen.add(candidate.id);
      rows.push({
        id: candidate.id,
        length: candidate.length as string,
        angle: candidate.angle as string,
        swings: candidate.swings as string,
        time: candidate.time as string,
      });
    }
    return rows;
  } catch {
    return [];
  }
}

export type TransformKind = "power" | "root" | "log";
export type Transform = { kind: TransformKind; n: number };

export const TRANSFORMS: readonly TransformKind[] = ["power", "root", "log"];
export const TRANSFORM_BOUNDS: Record<TransformKind, { min: number; max: number }> = {
  power: { min: -10, max: 10 },
  root: { min: 2, max: 10 },
  log: { min: 2, max: 10 },
};
export const DEFAULT_TRANSFORM: Transform = { kind: "power", n: 1 };

const SUPERSCRIPT: Record<string, string> = {
  "-": "⁻",
  "0": "⁰",
  "1": "¹",
  "2": "²",
  "3": "³",
  "4": "⁴",
  "5": "⁵",
  "6": "⁶",
  "7": "⁷",
  "8": "⁸",
  "9": "⁹",
};

const SUBSCRIPT: Record<string, string> = {
  "0": "₀",
  "1": "₁",
  "2": "₂",
  "3": "₃",
  "4": "₄",
  "5": "₅",
  "6": "₆",
  "7": "₇",
  "8": "₈",
  "9": "₉",
};

function superscript(value: number): string {
  return String(value)
    .split("")
    .map((character) => SUPERSCRIPT[character] ?? character)
    .join("");
}

function subscript(value: number): string {
  return String(value)
    .split("")
    .map((character) => SUBSCRIPT[character] ?? character)
    .join("");
}

/** Integer n clamped to what the chosen transformation accepts. */
export function normalizeTransform(kind: TransformKind, n: number): Transform {
  const { min, max } = TRANSFORM_BOUNDS[kind];
  const rounded = Number.isFinite(n) ? Math.round(n) : min;
  return { kind, n: Math.min(max, Math.max(min, rounded)) };
}

/** Apply one axis transformation; non-finite results are omitted from plots. */
export function transformValue(value: number, transform: Transform): number | null {
  const { kind, n } = transform;
  const bounds = TRANSFORM_BOUNDS[kind];
  if (!Number.isFinite(value) || value <= 0 || !Number.isInteger(n)) return null;
  if (n < bounds.min || n > bounds.max) return null;
  const result =
    kind === "power"
      ? value ** n
      : kind === "root"
        ? value ** (1 / n)
        : Math.log(value) / Math.log(n);
  return Number.isFinite(result) ? result : null;
}

function transformedParts(key: AxisKey, transform: Transform): { name: string; unit: string } {
  const { label, unit } = AXES[key];
  const { kind, n } = transform;
  if (kind === "log") return { name: `log${subscript(n)}(${label})`, unit: "" };
  if (kind === "root") {
    const prefix = n === 2 ? "√" : `${superscript(n)}√`;
    return { name: `${prefix}${label}`, unit: unit ? `${prefix}${unit}` : "" };
  }
  if (n === 1) return { name: label, unit };
  const suffix = superscript(n);
  return {
    name: `${label}${suffix}`,
    unit: unit && n !== 0 ? `${unit}${suffix}` : "",
  };
}

/** Axis name with its transformation and unit, e.g. "Period² (s²)", "³√Length (³√m)". */
export function axisTransformLabel(key: AxisKey, transform: Transform): string {
  const { name, unit } = transformedParts(key, transform);
  return unit ? `${name} (${unit})` : name;
}

/** Axis quantity with its transformation and unit, e.g. "Period² 1.69 s²". */
export function axisQuantity(key: AxisKey, transform: Transform, value: number): string {
  const { name, unit } = transformedParts(key, transform);
  return unit ? `${name} ${formatCell(value)} ${unit}` : `${name} ${formatCell(value)}`;
}

function sortValue(row: Row, key: SortKey): number | null {
  if (key === "id") return row.id;
  if (key === "period") return period(row);
  return fieldValue(row, key);
}

/** Invalid values stay at the bottom in both directions. Ties keep their current order. */
export function sortRows(rows: readonly Row[], sort: Sort | null): Row[] {
  if (!sort) return [...rows];
  const factor = sort.direction === "ascending" ? 1 : -1;
  return [...rows].sort((a, b) => {
    const left = sortValue(a, sort.key);
    const right = sortValue(b, sort.key);
    if (left === null && right === null) return 0;
    if (left === null) return 1;
    if (right === null) return -1;
    return (left - right) * factor;
  });
}

export type PlotPoint = { id: number; x: number; y: number };

/** Rows that can be plotted on the chosen transformed axes, in their current order. */
export function plotPoints(
  rows: readonly Row[],
  xKey: AxisKey = "length",
  yKey: AxisKey = "period",
  xTransform: Transform = DEFAULT_TRANSFORM,
  yTransform: Transform = DEFAULT_TRANSFORM,
): PlotPoint[] {
  return rows.flatMap((row) => {
    const rawX = axisValue(row, xKey);
    const rawY = axisValue(row, yKey);
    if (rawX === null || rawY === null) return [];
    const x = transformValue(rawX, xTransform);
    const y = transformValue(rawY, yTransform);
    return x !== null && y !== null ? [{ id: row.id, x, y }] : [];
  });
}

/** Two x positions spanning the data, widened slightly when all lengths are equal. */
export function lineXDomain(xs: readonly number[]): number[] {
  if (xs.length === 0) return [0, 1];
  const min = Math.min(...xs);
  const max = Math.max(...xs);
  const pad = Math.max(0.05, (max - min) * 0.1);
  return [min - pad, max + pad];
}

export function lineYValues(xs: readonly number[], slope: number, intercept: number): number[] {
  return xs.map((x) => slope * x + intercept);
}

export type Line = { slope: number; intercept: number };

/** Line y = mx + c through two points; null when they share an x value. */
export function lineThroughPoints(a: PlotPoint, b: PlotPoint): Line | null {
  const dx = b.x - a.x;
  if (dx === 0) return null;
  const slope = (b.y - a.y) / dx;
  return { slope, intercept: a.y - slope * a.x };
}

export function formatEquation(slope: number, intercept: number): string {
  const sign = intercept < 0 ? "−" : "+";
  return `y = ${slope.toFixed(2)}x ${sign} ${Math.abs(intercept).toFixed(2)}`;
}

export function nextSort(current: Sort | null, key: SortKey): Sort {
  if (current?.key === key) {
    return {
      key,
      direction: current.direction === "ascending" ? "descending" : "ascending",
    };
  }
  return { key, direction: "ascending" };
}
