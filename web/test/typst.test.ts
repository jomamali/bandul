import { expect, test } from "bun:test";
import { rewriteTypst } from "../src/choose";

test("rewriteTypst emits start at its position and strips expect", () => {
  expect(rewriteTypst("a\n{{start: T = 2 pi sqrt(L/g)}}\nb {{expect: T^2 < 1}} c")).toBe(
    'a\n<span class="alj-typst" data-typst="T = 2 pi sqrt(L/g)" data-kind="start"></span>\nb  c',
  );
});
