import { expect, test } from "bun:test";
import {
  axisQuantity,
  axisValue,
  createRow,
  fieldError,
  formatEquation,
  invalidFields,
  lineThroughPoints,
  lineXDomain,
  lineYValues,
  nextSort,
  period,
  plotPoints,
  poweredAxisLabel,
  sortRows,
  type Row,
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

test("plotPoints transforms powered axes and omits invalid rows", () => {
  const rows = [
    row(1, "0.5", "4", "5.2"),
    row(2, "bad", "4", "5.2"),
    row(3, "1.2", "3", "4.5"),
    row(4, "0.7", "4", "nope"),
  ];
  const points = plotPoints(rows, "length", "period", 2, 0.5);
  expect(points[0].id).toBe(1);
  expect(points[0].x).toBeCloseTo(0.25);
  expect(points[0].y).toBeCloseTo(Math.sqrt(1.3));
  expect(points[1].id).toBe(3);
  expect(points[1].x).toBeCloseTo(1.44);
  expect(points[1].y).toBeCloseTo(Math.sqrt(1.5));
  expect(plotPoints(rows, "angle", "time", 1, 2).map((point) => point.id)).toEqual([1, 2, 3]);
  expect(plotPoints(rows, "angle", "time", 1, 2)[0]).toEqual({
    id: 1,
    x: 30,
    y: 5.2 ** 2,
  });
});

test("poweredAxisLabel shows powered names and units, with radicals for half powers", () => {
  expect(poweredAxisLabel("length", 1)).toBe("Length (m)");
  expect(poweredAxisLabel("length", 2)).toBe("Length² (m²)");
  expect(poweredAxisLabel("period", 3)).toBe("Period³ (s³)");
  expect(poweredAxisLabel("length", 4)).toBe("Length⁴ (m⁴)");
  expect(poweredAxisLabel("length", 0.5)).toBe("√Length (√m)");
  expect(poweredAxisLabel("period", 0.5)).toBe("√Period (√s)");
  expect(poweredAxisLabel("length", 1.5)).toBe("√(Length³) (√(m³))");
  expect(poweredAxisLabel("period", 2.5)).toBe("√(Period⁵) (√(s⁵))");
  expect(poweredAxisLabel("length", 3.5)).toBe("√(Length⁷) (√(m⁷))");
  expect(poweredAxisLabel("swings", 1)).toBe("Swings");
  expect(poweredAxisLabel("swings", 2)).toBe("Swings²");
  expect(poweredAxisLabel("swings", 0.5)).toBe("√Swings");
  expect(poweredAxisLabel("swings", 1.5)).toBe("√(Swings³)");
});

test("axisQuantity formats a value with its powered axis name and unit", () => {
  expect(axisQuantity("length", 1, 0.5)).toBe("Length 0.5 m");
  expect(axisQuantity("period", 2, 1.69)).toBe("Period² 1.69 s²");
  expect(axisQuantity("angle", 1, 30)).toBe("Angle 30 °");
  expect(axisQuantity("swings", 0.5, 2)).toBe("√Swings 2");
});
