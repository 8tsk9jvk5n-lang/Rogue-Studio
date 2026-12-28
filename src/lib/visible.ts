/**
 * Repeats `fn` while the window is visible. Hidden or minimised, the timer
 * doesn't exist at all; coming back runs `fn` at once. Every repeating timer
 * in the interface goes through here, so a window behind a game costs nothing.
 * Returns the function that stops it.
 */
export function whileVisible(fn: () => unknown, everyMs: number): () => void {
  let timer: ReturnType<typeof setInterval> | undefined;
  const stop = () => {
    clearInterval(timer);
    timer = undefined;
  };
  const start = () => {
    timer ??= setInterval(fn, everyMs);
  };
  const change = () => {
    if (document.visibilityState !== "visible") return stop();
    if (timer === undefined) fn();
    start();
  };
  if (document.visibilityState === "visible") start();
  document.addEventListener("visibilitychange", change);
  return () => {
    stop();
    document.removeEventListener("visibilitychange", change);
  };
}

/** `next`, or `prev` when both hold the same data, so React skips the redraw. */
export function keepSame<T>(prev: T, next: T): T {
  return JSON.stringify(prev) === JSON.stringify(next) ? prev : next;
}
