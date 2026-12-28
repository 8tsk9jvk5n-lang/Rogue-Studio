import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { keepSame, whileVisible } from "../lib/visible";

function setVisible(v: boolean) {
  vi.spyOn(document, "visibilityState", "get").mockReturnValue(v ? "visible" : "hidden");
  document.dispatchEvent(new Event("visibilitychange"));
}

describe("whileVisible", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("has no timer while hidden, and catches up on return", () => {
    const fn = vi.fn();
    const stop = whileVisible(fn, 1000);
    vi.advanceTimersByTime(3000);
    expect(fn).toHaveBeenCalledTimes(3);
    setVisible(false);
    expect(vi.getTimerCount()).toBe(0);
    vi.advanceTimersByTime(60_000);
    expect(fn).toHaveBeenCalledTimes(3);
    setVisible(true);
    expect(fn).toHaveBeenCalledTimes(4);
    vi.advanceTimersByTime(1000);
    expect(fn).toHaveBeenCalledTimes(5);
    stop();
    expect(vi.getTimerCount()).toBe(0);
    setVisible(true);
    expect(fn).toHaveBeenCalledTimes(5);
  });

  it("started while hidden, waits for the window", () => {
    vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    const stop = whileVisible(vi.fn(), 1000);
    expect(vi.getTimerCount()).toBe(0);
    stop();
  });
});

it("keepSame keeps the old object when nothing changed", () => {
  const a = { x: [1, 2] };
  expect(keepSame(a, { x: [1, 2] })).toBe(a);
  expect(keepSame(a, { x: [1, 3] })).toEqual({ x: [1, 3] });
});

it("no component repeats work outside whileVisible", () => {
  // A plain setInterval keeps running behind a game.
  const files = import.meta.glob("../**/*.{ts,tsx}", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
  const bad = Object.entries(files).filter(([f, code]) => !f.includes("__tests__") && !f.startsWith("./") && !f.endsWith("lib/visible.ts") && code.includes("setInterval("));
  expect(bad.map(([f]) => f)).toEqual([]);
});
