import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useReducer,
  useState,
  type ReactNode,
} from "react";
import { type Backend, toBackendError } from "../lib/backend";
import type {
  AppInfo,
  AppSettings,
  AppSettingsPatch,
  EngineStatus,
  ErrorPayload,
  Profile,
  ProfileSettings,
  ProfileTemplateId,
  SelfTestReport,
} from "../lib/types";
import { isSectionId, type SectionId } from "./sections";

type Status = "loading" | "ready" | "startupError" | "unreachable";

interface State {
  status: Status;
  error: ErrorPayload | null;
  app: AppInfo | null;
  settings: AppSettings | null;
  profiles: Profile[];
  engine: EngineStatus | null;
}

type Action =
  | { type: "loaded"; app: AppInfo; settings: AppSettings; profiles: Profile[]; engine: EngineStatus }
  | { type: "startupError"; app: AppInfo; error: ErrorPayload; engine: EngineStatus }
  | { type: "unreachable"; error: ErrorPayload }
  | { type: "settings"; settings: AppSettings }
  | { type: "profiles"; profiles: Profile[] }
  | { type: "profile"; profile: Profile }
  | { type: "engine"; engine: EngineStatus };

const initial: State = { status: "loading", error: null, app: null, settings: null, profiles: [], engine: null };

function sortProfiles(p: Profile[]): Profile[] {
  return [...p].sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: "base" }));
}

function reducer(state: State, a: Action): State {
  switch (a.type) {
    case "loaded":
      return { ...state, status: "ready", error: null, app: a.app, settings: a.settings, profiles: sortProfiles(a.profiles), engine: a.engine };
    case "startupError":
      return { ...state, status: "startupError", error: a.error, app: a.app, engine: a.engine };
    case "unreachable":
      return { ...state, status: "unreachable", error: a.error };
    case "settings":
      return { ...state, settings: a.settings };
    case "profiles":
      return { ...state, profiles: sortProfiles(a.profiles) };
    case "engine":
      return { ...state, engine: a.engine };
    case "profile": {
      const exists = state.profiles.some((p) => p.id === a.profile.id);
      const profiles = exists
        ? state.profiles.map((p) => (p.id === a.profile.id ? a.profile : p))
        : [...state.profiles, a.profile];
      return { ...state, profiles: sortProfiles(profiles) };
    }
  }
}

export interface AppApi {
  state: State;
  backend: Backend;
  activeProfile: Profile | null;
  section: SectionId;
  reload(): Promise<void>;
  navigate(section: SectionId): void;
  updateSettings(patch: AppSettingsPatch): Promise<AppSettings>;
  createProfile(name: string, template: ProfileTemplateId): Promise<Profile>;
  renameProfile(id: string, name: string): Promise<Profile>;
  duplicateProfile(id: string, name: string): Promise<Profile>;
  deleteProfile(id: string): Promise<void>;
  setActiveProfile(id: string): Promise<void>;
  saveProfileSettings(id: string, settings: ProfileSettings): Promise<Profile>;
  /** Last keychain self-test result this session (shared by every screen). */
  selfTest: SelfTestReport | null;
  selfTestRunning: boolean;
  runSelfTest(): Promise<void>;
}

const Ctx = createContext<AppApi | null>(null);

export function AppProvider({ backend, children }: { backend: Backend; children: ReactNode }) {
  const [state, dispatch] = useReducer(reducer, initial);
  const [selfTest, setSelfTest] = useState<SelfTestReport | null>(null);
  const [selfTestRunning, setSelfTestRunning] = useState(false);

  const runSelfTest = useCallback(async () => {
    setSelfTestRunning(true);
    try {
      setSelfTest(await backend.runSecureStorageSelfTest());
    } catch (e) {
      setSelfTest({ ok: false, backend: "unknown", detail: toBackendError(e).message });
    } finally {
      setSelfTestRunning(false);
    }
  }, [backend]);

  const reload = useCallback(async () => {
    try {
      const b = await backend.getBootstrap();
      if (b.startupError || !b.settings) {
        dispatch({ type: "startupError", app: b.app, engine: b.engine, error: b.startupError ?? { code: "unknown", message: "Settings unavailable." } });
      } else {
        dispatch({ type: "loaded", app: b.app, settings: b.settings, profiles: b.profiles, engine: b.engine });
      }
    } catch (e) {
      const err = toBackendError(e);
      dispatch({ type: "unreachable", error: { code: err.code, message: err.message } });
    }
  }, [backend]);

  useEffect(() => {
    void reload();
  }, [reload]);

  // The engine starts in the background; pick up its state when it changes,
  // and re-read it once after bootstrap in case the event fired earlier.
  useEffect(() => {
    const off = backend.onEngineStatus((engine) => dispatch({ type: "engine", engine }));
    return off;
  }, [backend]);
  useEffect(() => {
    if (state.status !== "ready" || state.engine?.state !== "initializing") return;
    const t = setTimeout(() => {
      backend.getEngineStatus().then((engine) => dispatch({ type: "engine", engine })).catch(() => {});
    }, 1500);
    return () => clearTimeout(t);
  }, [backend, state.status, state.engine]);

  // Applies the reduce-motion preference globally.
  useEffect(() => {
    document.documentElement.classList.toggle("reduce-motion", !!state.settings?.reduceMotion);
  }, [state.settings?.reduceMotion]);

  const updateSettings = useCallback(
    async (patch: AppSettingsPatch) => {
      const s = await backend.updateAppSettings(patch);
      dispatch({ type: "settings", settings: s });
      return s;
    },
    [backend],
  );

  const navigate = useCallback(
    (section: SectionId) => {
      // Optimistic: the view changes immediately; persistence failure is
      // non-fatal and only means the section is not restored next launch.
      if (state.settings) dispatch({ type: "settings", settings: { ...state.settings, lastSection: section } });
      backend.updateAppSettings({ lastSection: section }).catch(() => {});
    },
    [backend, state.settings],
  );

  const api = useMemo<AppApi>(() => {
    const lastSection = state.settings?.lastSection ?? "overview";
    return {
      state,
      backend,
      activeProfile: state.profiles.find((p) => p.id === state.settings?.activeProfileId) ?? null,
      section: isSectionId(lastSection) ? lastSection : "overview",
      reload,
      navigate,
      updateSettings,
      selfTest,
      selfTestRunning,
      runSelfTest,
      async createProfile(name, template) {
        const p = await backend.createProfile(name, template);
        dispatch({ type: "profile", profile: p });
        return p;
      },
      async renameProfile(id, name) {
        const p = await backend.renameProfile(id, name);
        dispatch({ type: "profile", profile: p });
        return p;
      },
      async duplicateProfile(id, name) {
        const p = await backend.duplicateProfile(id, name);
        dispatch({ type: "profile", profile: p });
        return p;
      },
      async deleteProfile(id) {
        const r = await backend.deleteProfile(id);
        dispatch({ type: "profiles", profiles: r.profiles });
        dispatch({ type: "settings", settings: r.settings });
      },
      async setActiveProfile(id) {
        const s = await backend.setActiveProfile(id);
        dispatch({ type: "settings", settings: s });
      },
      async saveProfileSettings(id, settings) {
        const p = await backend.updateProfileSettings(id, settings);
        dispatch({ type: "profile", profile: p });
        return p;
      },
    };
  }, [state, backend, reload, navigate, updateSettings, selfTest, selfTestRunning, runSelfTest]);

  return <Ctx.Provider value={api}>{children}</Ctx.Provider>;
}

export function useApp(): AppApi {
  const v = useContext(Ctx);
  if (!v) throw new Error("useApp must be used inside <AppProvider>");
  return v;
}

/** Narrowed accessor for components that render only when status is "ready". */
export function useReadyApp() {
  const app = useApp();
  const { settings, app: info, engine } = app.state;
  if (!settings || !info || !engine) throw new Error("App state not ready");
  return { ...app, settings, info, engine, isPro: settings.uiMode === "professional" };
}
