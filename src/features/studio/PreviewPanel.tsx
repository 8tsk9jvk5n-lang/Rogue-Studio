import { useEffect, useRef, useState, type ReactNode } from "react";
import { useReadyApp } from "../../app/AppContext";
import { toBackendError } from "../../lib/backend";

/** Wait before asking again when no picture came. */
const RETRY_MS = 250;

/**
 * Shows the program output. The engine draws preview frames only while this
 * panel is mounted and the window is visible. Each request waits in the
 * engine until the picture changed, so a still scene costs nothing and a slow
 * machine never queues frames. Frames go straight to the <img>, past React.
 */
export function PreviewPanel({ feed = "program", title = "Program preview", compact = false, canvas, children }: {
  feed?: "program" | "studio";
  title?: string;
  compact?: boolean;
  /** Shape of the picture; 16:9 while it isn't known. */
  canvas?: { width: number; height: number };
  /** Lies over the picture. */
  children?: ReactNode;
}) {
  const { backend, engine } = useReadyApp();
  const ready = engine.state === "ready";
  const [enabled, setEnabled] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [hasFrame, setHasFrame] = useState(false);
  const img = useRef<HTMLImageElement>(null);

  useEffect(() => {
    if (!ready) return;
    let on = false;
    const apply = (want: boolean) => {
      if (want === on) return;
      on = want;
      // The program panel switches the engine's preview (both feeds) on and
      // off; the Studio-mode panel beside it only follows the window.
      if (feed === "studio") return setEnabled(want);
      if (!want) setEnabled(false);
      backend
        .setPreview(want)
        .then(() => setEnabled(on && want))
        .catch((e) => setError(toBackendError(e).message));
    };
    const onVisibility = () => apply(document.visibilityState === "visible");
    onVisibility();
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      document.removeEventListener("visibilitychange", onVisibility);
      if (feed === "program" && on) backend.setPreview(false).catch(() => {});
    };
  }, [backend, ready, feed]);

  useEffect(() => {
    const el = img.current;
    if (!enabled || !el) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    // Zero and below: a new viewer, who gets the current picture at once.
    let n = -Math.floor(Math.random() * 1e9);
    let seen = false;
    const ask = () => {
      n = seen ? Math.max(1, n + 1) : n - 1;
      const url = feed === "studio" ? backend.studioPreviewUrl(n) : backend.previewUrl(n);
      if (url) el.src = url;
    };
    el.onload = () => {
      seen = true;
      setHasFrame(true);
      ask();
    };
    el.onerror = () => {
      timer = setTimeout(ask, RETRY_MS);
    };
    ask();
    return () => {
      clearTimeout(timer);
      el.onload = el.onerror = null;
    };
  }, [backend, enabled, feed]);

  const shape = canvas ? canvas.width / canvas.height : 16 / 9;
  return (
    <figure className="flex h-full min-h-0 min-w-0 flex-col">
      {compact && <figcaption className="pb-1 text-center text-xs text-muted">{title}</figcaption>}
      {/* As big as fits here, in the shape of the canvas. */}
      <div className="flex min-h-0 flex-1 items-center justify-center" style={{ containerType: "size" }}>
        <div className="relative" style={{ aspectRatio: shape, width: `min(100cqw, calc(100cqh * ${shape}))` }}>
          <div className="absolute inset-0 overflow-hidden rounded bg-black outline outline-1 outline-line">
            {ready && <img ref={img} alt={title} className={hasFrame ? "h-full w-full object-contain" : "h-full w-full object-contain opacity-0"} />}
            {!hasFrame && (
              <p className="absolute inset-0 flex items-center justify-center p-6 text-center text-sm text-muted">
                {error ?? (ready ? "Waiting for the first frame…" : "The preview appears when the media engine is running.")}
              </p>
            )}
          </div>
          {children}
        </div>
      </div>
    </figure>
  );
}
