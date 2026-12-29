import { expect, test } from "bun:test";
import {
  DEFAULT_TRANSFORM,
  axisQuantity,
  axisTransformLabel,
  axisValue,
  createRow,
  fieldError,
  formatEquation,
  invalidFields,
  lineThroughPoints,
  lineXDomain,
  lineYValues,
  nextSort,
  normalizeTransform,
  parseStoredRows,
  period,
  plotPoints,
  sortRows,
  transformValue,
  type Row,
  type Transform,
} from "../src/table";

const row = (id: number, length: string, swings: string, time: string): Row => ({
  id,
  length,
  angle: "30",
  swings,
  time,
});

test("period is time divided by swings when every cell is valid", () => {
  expect(period(createRow(1, { length: 0.5, angle: 30, swings: 4, time: 5.2 }))).toBe(1.3);
  expect(period(row(1, "0.5", " 4 ", " 5.2 "))).toBe(1.3);
});

test("invalid cells are reported and suppress the period", () => {
  const bad = row(1, "0.5", "2.5", "5");
  expect(fieldError(bad, "swings")).toBe("Positive whole number required");
  expect(invalidFields(bad)).toEqual(["swings"]);
  expect(period(bad)).toBeNull();
  expect(period(row(1, "-1", "4", "5"))).toBeNull();
  expect(period(row(1, "abc", "4", "5"))).toBeNull();
  expect(period(row(1, "0.5", "4", ""))).toBeNull();
  expect(fieldError(row(1, "0.5", "4", "5"), "time")).toBeNull();
});

test("createRow keeps up to three decimals without trailing zeros", () => {
  expect(createRow(2, { length: 0.5004, angle: 30, swings: 3, time: 5.21999 })).toEqual({
    id: 2,
    length: "0.5",
    angle: "30",
    swings: "3",
    time: "5.22",
  });
});

test("parseStoredRows keeps valid unique rows and discards corrupt storage", () => {
  const valid = row(1, "0.5", "4", "5.2");
  const stored = JSON.stringify([
    valid,
    row(1, "9", "9", "9"),
    { ...row(2, "0.7", "3", "4.5"), extra: "ignored" },
    { ...row(3, "0.8", "3", "4.5"), length: 0.8 },
    null,
  ]);
  expect(parseStoredRows(stored)).toEqual([valid, row(2, "0.7", "3", "4.5")]);
  expect(parseStoredRows(null)).toEqual([]);
  expect(parseStoredRows("{bad json")).toEqual([]);
  expect(parseStoredRows('{"rows":[]}')).toEqual([]);
});

test("sorting keeps invalid values last in both directions and is stable", () => {
  const rows = [
    row(1, "0.4", "2", "2"),
    row(2, "bad", "2", "2"),
    row(3, "0.6", "3", "2"),
    row(4, "0.4", "3", "2"),
  ];
  expect(sortRows(rows, { key: "length", direction: "ascending" }).map((r) => r.id)).toEqual([
    1, 4, 3, 2,
  ]);
  expect(sortRows(rows, { key: "length", direction: "descending" }).map((r) => r.id)).toEqual([
    3, 1, 4, 2,
  ]);
  expect(rows.map((r) => r.id)).toEqual([1, 2, 3, 4]);
});

test("period sorting leaves rows with an invalid cell at the bottom", () => {
  const rows = [row(1, "0.5", "2", "6"), row(2, "0.5", "3", "3"), row(3, "bad", "2", "1")];
  expect(sortRows(rows, { key: "period", direction: "ascending" }).map((r) => r.id)).toEqual([
    2, 1, 3,
  ]);
  expect(sortRows(rows, { key: "period", direction: "descending" }).map((r) => r.id)).toEqual([
    1, 2, 3,
  ]);
});

test("nextSort toggles the active column and starts new columns ascending", () => {
  expect(nextSort(null, "time")).toEqual({ key: "time", direction: "ascending" });
  const descending = nextSort({ key: "time", direction: "ascending" }, "time");
  expect(descending).toEqual({ key: "time", direction: "descending" });
  expect(nextSort(descending, "swings")).toEqual({ key: "swings", direction: "ascending" });
});

test("plotPoints keeps only rows with valid length and period", () => {
  const rows = [
    row(1, "0.5", "4", "5.2"),
    row(2, "bad", "4", "5.2"),
    row(3, "1.2", "3", "4.5"),
    row(4, "0.8", "2.5", "3"),
  ];
  const identity: Transform = { kind: "power", n: 1 };
  expect(plotPoints(rows, "length", "period", identity, identity)).toEqual([
    { id: 1, x: 0.5, y: 1.3 },
    { id: 3, x: 1.2, y: 1.5 },
  ]);
  expect(plotPoints(rows)).toEqual([
    { id: 1, x: 0.5, y: 1.3 },
    { id: 3, x: 1.2, y: 1.5 },
  ]);
});

test("line domain spans the data and defaults to the line y = x", () => {
  const domain = lineXDomain([0.5, 1.2]);
  expect(domain[0]).toBeCloseTo(0.43);
  expect(domain[1]).toBeCloseTo(1.27);
  expect(lineYValues(domain, 1, 0)).toEqual(domain);
  expect(lineXDomain([0.5, 0.5])).toEqual([0.45, 0.55]);
  expect(lineXDomain([])).toEqual([0, 1]);
});

test("equation text matches the slope and intercept signs", () => {
  expect(formatEquation(1, 0)).toBe("y = 1.00x + 0.00");
  expect(formatEquation(1.25, -0.5)).toBe("y = 1.25x − 0.50");
});

test("lineThroughPoints calculates the line between two points", () => {
  const first = { id: 1, x: 0.5, y: 1 };
  const second = { id: 2, x: 1.5, y: 2 };
  const line = lineThroughPoints(first, second)!;
  expect(line.slope).toBeCloseTo(1);
  expect(line.intercept).toBeCloseTo(0.5);
  expect(line.slope * first.x + line.intercept).toBeCloseTo(first.y);
  expect(line.slope * second.x + line.intercept).toBeCloseTo(second.y);
  const negative = lineThroughPoints(
    { id: 1, x: 0.5, y: 2 },
    { id: 2, x: 1.5, y: 1 },
  )!;
  expect(negative.slope).toBeCloseTo(-1);
  expect(negative.intercept).toBeCloseTo(2.5);
});

test("lineThroughPoints rejects points with the same x value", () => {
  expect(
    lineThroughPoints({ id: 1, x: 0.5, y: 1 }, { id: 2, x: 0.5, y: 2 }),
  ).toBeNull();
});

test("axisValue reads every axis including period", () => {
  const sample = row(1, "0.5", "4", "5.2");
  expect(axisValue(sample, "length")).toBe(0.5);
  expect(axisValue(sample, "angle")).toBe(30);
  expect(axisValue(sample, "swings")).toBe(4);
  expect(axisValue(sample, "time")).toBe(5.2);
  expect(axisValue(sample, "period")).toBe(1.3);
  expect(axisValue(row(2, "bad", "4", "5.2"), "period")).toBeNull();
});

test("plotPoints applies integer power, root, and log transformations", () => {
  const rows = [
    row(1, "0.5", "4", "5.2"),
    row(2, "bad", "4", "5.2"),
    row(3, "1.2", "3", "4.5"),
    row(4, "0.7", "4", "nope"),
  ];
  const power: Transform = { kind: "power", n: 2 };
  const root: Transform = { kind: "root", n: 2 };
  const cubeRoot: Transform = { kind: "root", n: 3 };
  const log2: Transform = { kind: "log", n: 2 };
  const points = plotPoints(rows, "length", "period", power, root);
  expect(points[0].id).toBe(1);
  expect(points[0].x).toBeCloseTo(0.25);
  expect(points[0].y).toBeCloseTo(Math.sqrt(1.3));
  expect(points[1].id).toBe(3);
  expect(points[1].x).toBeCloseTo(1.44);
  expect(points[1].y).toBeCloseTo(Math.sqrt(1.5));
  expect(plotPoints(rows, "angle", "time", cubeRoot, log2)[0]).toEqual({
    id: 1,
    x: 30 ** (1 / 3),
    y: Math.log(5.2) / Math.log(2),
  });
});

test("transformValue handles negative powers, zero, and invalid log bases", () => {
  expect(transformValue(2, { kind: "power", n: 3 })).toBe(8);
  expect(transformValue(2, { kind: "power", n: -1 })).toBe(0.5);
  expect(transformValue(2, { kind: "power", n: 0 })).toBe(1);
  expect(transformValue(8, { kind: "root", n: 3 })).toBeCloseTo(2);
  expect(transformValue(8, { kind: "log", n: 2 })).toBe(3);
  expect(transformValue(0, { kind: "root", n: 2 })).toBeNull();
  expect(transformValue(8, { kind: "log", n: 1 })).toBeNull();
  expect(transformValue(1e200, { kind: "power", n: 10 })).toBeNull();
});

test("normalizeTransform rounds and clamps n to each transformation's integer range", () => {
  expect(normalizeTransform("power", 3.6)).toEqual({ kind: "power", n: 4 });
  expect(normalizeTransform("power", -20)).toEqual({ kind: "power", n: -10 });
  expect(normalizeTransform("root", 1)).toEqual({ kind: "root", n: 2 });
  expect(normalizeTransform("log", 20)).toEqual({ kind: "log", n: 10 });
  expect(DEFAULT_TRANSFORM).toEqual({ kind: "power", n: 1 });
});

test("axisTransformLabel names power, root, and log axes with units where meaningful", () => {
  expect(axisTransformLabel("length", { kind: "power", n: 1 })).toBe("Length (m)");
  expect(axisTransformLabel("length", { kind: "power", n: 2 })).toBe("Length² (m²)");
  expect(axisTransformLabel("period", { kind: "power", n: 3 })).toBe("Period³ (s³)");
  expect(axisTransformLabel("length", { kind: "power", n: -2 })).toBe("Length⁻² (m⁻²)");
  expect(axisTransformLabel("length", { kind: "power", n: 0 })).toBe("Length⁰");
  expect(axisTransformLabel("length", { kind: "root", n: 2 })).toBe("√Length (√m)");
  expect(axisTransformLabel("period", { kind: "root", n: 3 })).toBe("³√Period (³√s)");
  expect(axisTransformLabel("length", { kind: "log", n: 2 })).toBe("log₂(Length)");
  expect(axisTransformLabel("period", { kind: "log", n: 10 })).toBe("log₁₀(Period)");
  expect(axisTransformLabel("swings", { kind: "root", n: 2 })).toBe("√Swings");
  expect(axisTransformLabel("swings", { kind: "log", n: 3 })).toBe("log₃(Swings)");
});

test("axisQuantity formats a transformed value with its name and unit", () => {
  expect(axisQuantity("length", { kind: "power", n: 1 }, 0.5)).toBe("Length 0.5 m");
  expect(axisQuantity("period", { kind: "power", n: 2 }, 1.69)).toBe("Period² 1.69 s²");
  expect(axisQuantity("angle", { kind: "power", n: 1 }, 30)).toBe("Angle 30 °");
  expect(axisQuantity("swings", { kind: "root", n: 2 }, 1.41)).toBe("√Swings 1.41");
  expect(axisQuantity("time", { kind: "log", n: 2 }, 3)).toBe("log₂(Time) 3");
});
