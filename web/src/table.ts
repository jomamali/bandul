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

const SUPERSCRIPT: Record<string, string> = {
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

function superscript(value: number): string {
  return String(value)
    .split("")
    .map((digit) => SUPERSCRIPT[digit])
    .join("");
}

function poweredParts(key: AxisKey, power: number): { name: string; unit: string } {
  const { label, unit } = AXES[key];
  if (power === 1) return { name: label, unit };
  if (Number.isInteger(power)) {
    const suffix = superscript(power);
    return { name: `${label}${suffix}`, unit: unit ? `${unit}${suffix}` : "" };
  }
  // Only half powers are offered; sqrt(x) and sqrt(x^3), sqrt(x^5), ...
  const exponent = Math.round(power * 2);
  const radical = (base: string) =>
    exponent === 1 ? `√${base}` : `√(${base}${superscript(exponent)})`;
  return { name: radical(label), unit: unit ? radical(unit) : "" };
}

/** Axis name with power and unit, e.g. "Period² (s²)", "√Length (√m)", "Swings". */
export function poweredAxisLabel(key: AxisKey, power: number): string {
  const { name, unit } = poweredParts(key, power);
  return unit ? `${name} (${unit})` : name;
}

/** Axis value with powered name and unit, e.g. "Period² 1.69 s²". */
export function axisQuantity(key: AxisKey, power: number, value: number): string {
  const { name, unit } = poweredParts(key, power);
  return unit
    ? `${name} ${formatCell(value)} ${unit}`
    : `${name} ${formatCell(value)}`;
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

/** Rows that can be plotted on the chosen powered axes, in their current order. */
export function plotPoints(
  rows: readonly Row[],
  xKey: AxisKey = "length",
  yKey: AxisKey = "period",
  xPower = 1,
  yPower = 1,
): PlotPoint[] {
  return rows.flatMap((row) => {
    const rawX = axisValue(row, xKey);
    const rawY = axisValue(row, yKey);
    if (rawX === null || rawY === null) return [];
    const x = rawX ** xPower;
    const y = rawY ** yPower;
    return Number.isFinite(x) && Number.isFinite(y) ? [{ id: row.id, x, y }] : [];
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
