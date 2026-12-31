// The title and category of the stream, on every platform at once.
import { Check, Search } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, cx, Dialog, Field, Spinner, TextInput } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { StreamCategory, StreamInfo } from "../../lib/types";

export function StreamInfoDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { backend, navigate } = useReadyApp();
  const [infos, setInfos] = useState<StreamInfo[] | null>(null);
  const [title, setTitle] = useState("");
  const [typed, setTyped] = useState(false);
  const [chosen, setChosen] = useState<Record<string, StreamCategory>>({});
  const [failed, setFailed] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const [busy, setBusy] = useState(false);

  const load = useCallback(() => {
    setInfos(null);
    setError(null);
    return backend
      .getStreamInfo()
      .then((l) => {
        setInfos(l);
        setTitle(l.find((i) => i.title)?.title ?? "");
      })
      .catch((e) => {
        setInfos([]);
        setError(toBackendError(e).message);
      });
  }, [backend]);
  useEffect(() => {
    if (!open) return;
    setTyped(false);
    setChosen({});
    setFailed({});
    setSaved(false);
    void load();
  }, [open, load]);

  const usable = (infos ?? []).filter((i) => !i.problem);
  const differ = !typed && new Set(usable.map((i) => i.title)).size > 1;
  const changes = usable
    .map((i) => ({ i, title: typed && title.trim() !== i.title ? title.trim() : null, category: chosen[i.platform] && chosen[i.platform].id !== i.category?.id ? chosen[i.platform] : null }))
    .filter((c) => c.title !== null || c.category);

  async function save() {
    setBusy(true);
    setSaved(false);
    const bad: Record<string, string> = {};
    const done: typeof changes = [];
    // One that fails doesn't stop the others.
    for (const c of changes) {
      try {
        await backend.setStreamInfo(c.i.platform, c.title, c.category?.id ?? null);
        done.push(c);
      } catch (e) {
        bad[c.i.platform] = toBackendError(e).message;
      }
    }
    setInfos((l) =>
      (l ?? []).map((i) => {
        const c = done.find((d) => d.i.platform === i.platform);
        return c ? { ...i, title: c.title ?? i.title, category: c.category ?? i.category } : i;
      }),
    );
    setFailed(bad);
    setSaved(!Object.keys(bad).length);
    setBusy(false);
  }

  const nobody = infos !== null && infos.length === 0;
  const toBot = () => {
    onClose();
    navigate("bot");
  };
  return (
    <Dialog
      open={open}
      title="Title & category"
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>{saved ? "Done" : "Cancel"}</Button>
          {nobody ? (
            <Button variant="primary" onClick={toBot}>Open Bot & Commands</Button>
          ) : (
            <Button variant="primary" busy={busy} disabled={!changes.length || (typed && !title.trim())} onClick={() => void save()}>Save</Button>
          )}
        </>
      }
    >
      {infos === null ? (
        <Spinner label="Asking your platforms…" />
      ) : nobody ? (
        error ? <p role="alert" className="text-sm text-danger">{error}</p> : <p className="text-sm">Sign in to Twitch, YouTube or Kick under Bot & Commands first. Then you can change your title here.</p>
      ) : (
        <div className="space-y-4">
          {usable.length > 0 && (
            <Field label="Title" htmlFor="si-title" hint={differ ? "Your platforms have different titles now. Typing here gives them all the same one." : usable.length > 1 ? `For ${usable.map((i) => i.name).join(", ")}` : undefined}>
              <TextInput id="si-title" value={title} maxLength={140} onChange={(e) => { setTitle(e.target.value); setTyped(true); setSaved(false); }} />
            </Field>
          )}
          {infos.map((i) => (
            <div key={i.platform} className="space-y-1.5">
              {i.problem ? (
                <>
                  <p className="text-sm font-medium">{i.name}</p>
                  <p className="text-sm text-warning">{i.problem}</p>
                </>
              ) : (
                i.hasCategories && (
                  <CategoryPicker
                    info={i}
                    chosen={chosen[i.platform] ?? i.category}
                    onChoose={(c) => {
                      setChosen((all) => ({ ...all, [i.platform]: c }));
                      setSaved(false);
                    }}
                  />
                )
              )}
              {failed[i.platform] && <p role="alert" className="text-sm text-danger">{i.name}: {failed[i.platform]}</p>}
            </div>
          ))}
          {infos.some((i) => i.problem) && <Button size="sm" onClick={toBot}>Open Bot & Commands</Button>}
          {saved && <p role="status" className="flex items-center gap-1.5 text-sm text-success"><Check className="size-4" aria-hidden /> Saved.</p>}
        </div>
      )}
    </Dialog>
  );
}

function CategoryPicker({ info, chosen, onChoose }: { info: StreamInfo; chosen: StreamCategory | null; onChoose: (c: StreamCategory) => void }) {
  const { backend } = useReadyApp();
  const [query, setQuery] = useState("");
  const [found, setFound] = useState<StreamCategory[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const turn = useRef(0);
  useEffect(() => {
    const mine = ++turn.current;
    setError(null);
    if (!query.trim()) return setFound(null);
    // Waits until you stop typing.
    const t = setTimeout(() => {
      backend.searchStreamCategories(info.platform, query.trim()).then(
        (l) => mine === turn.current && setFound(l),
        (e) => mine === turn.current && (setFound(null), setError(toBackendError(e).message)),
      );
    }, 300);
    return () => clearTimeout(t);
  }, [backend, info.platform, query]);
  const id = `si-cat-${info.platform}`;
  return (
    <Field label={`Category on ${info.name}`} htmlFor={id} error={error} hint={`Now: ${chosen?.name ?? "none"}`}>
      <div className="relative">
        <Search className="pointer-events-none absolute top-2.5 left-2.5 size-4 text-muted" aria-hidden />
        <TextInput id={id} className="pl-8" value={query} placeholder="Search a game or category" onChange={(e) => setQuery(e.target.value)} />
      </div>
      {found && (
        <ul aria-label={`Categories on ${info.name}`} className="mt-1 max-h-40 overflow-y-auto rounded-md border border-line p-1">
          {found.length === 0 && <li className="px-2 py-1.5 text-sm text-muted">Nothing found.</li>}
          {found.map((c) => (
            <li key={c.id}>
              <button
                type="button"
                className={cx("flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-sm hover:bg-accent-soft", c.id === chosen?.id && "font-medium")}
                onClick={() => {
                  onChoose(c);
                  setQuery("");
                }}
              >
                {c.name}
              </button>
            </li>
          ))}
        </ul>
      )}
    </Field>
  );
}
