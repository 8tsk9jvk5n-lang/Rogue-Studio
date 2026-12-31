import { useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { keepSame, whileVisible } from "../../lib/visible";
import type { SceneLayout, ScenesState } from "../../lib/types";

const LAYOUT_MS = 2000;

/**
 * The canvas and the size of each layer's picture, for the scene that's being
 * edited. Asked again now and then: a captured window can change its size.
 */
export function useSceneLayout(st: ScenesState | null): SceneLayout | null {
  const { backend, engine } = useReadyApp();
  const [layout, setLayout] = useState<SceneLayout | null>(null);
  const sceneId = st && (st.studioSceneId ?? st.activeSceneId);
  const ready = engine.state === "ready";
  // What decides the sizes: not where the layers are.
  const sources = JSON.stringify(st?.collection.scenes.find((s) => s.id === sceneId)?.items.map((i) => [i.id, i.source, i.filters]));

  useEffect(() => {
    if (!sceneId || !ready) return;
    let on = true;
    const ask = () =>
      backend.getSceneLayout(sceneId).then(
        (next) => on && setLayout((old) => (old ? keepSame(old, next) : next)),
        () => {},
      );
    void ask();
    // New sources need a moment before they know their size.
    const soon = setTimeout(ask, 300);
    const stop = whileVisible(ask, LAYOUT_MS);
    return () => {
      on = false;
      clearTimeout(soon);
      stop();
    };
  }, [backend, sceneId, ready, sources]);
  return layout;
}
