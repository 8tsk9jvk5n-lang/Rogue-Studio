// TEST ONLY. An in-memory Backend that mimics the Rust core's contract
// (unique names, at-least-one profile, active-profile reassignment) closely
// enough to exercise UI flows. It is never bundled into the app.

import { BackendError, type Backend } from "../lib/backend";
import type {
  AppSettings,
  Collection,
  EngineStatus,
  OutputStats,
  SceneItem,
  ScenesState,
  SourceSpec,
  Transform,
  Profile,
  ProfileSettings,
  ProfileTemplateId,
  TemplateInfo,
} from "../lib/types";

const baseSettings = (w: number, h: number, fps: ProfileSettings["video"]["fps"]): ProfileSettings => ({
  video: {
    baseWidth: 1920,
    baseHeight: 1080,
    outputWidth: w,
    outputHeight: h,
    fps,
    scaleFilter: "bicubic",
    colorFormat: "nv12",
    colorSpace: "rec709",
    colorRange: "limited",
  },
  recording: { directory: null, container: "fragmentedMp4", filenamePattern: "Rogue Studio %Y-%m-%d %H-%M-%S", lowDiskWarningGb: 10, videoBitrateKbps: 12000, audioTracks: 1, replaySeconds: 30, replayMaxMb: 512 },
  audio: { sampleRate: "48000", channels: "stereo" },
});

export const TEMPLATES: TemplateInfo[] = [
  { id: "light", settings: baseSettings(1280, 720, "30") },
  { id: "standard", settings: baseSettings(1920, 1080, "30") },
  { id: "gaming", settings: baseSettings(1280, 720, "60") },
  { id: "highQuality", settings: baseSettings(1920, 1080, "60") },
];

const ENGINE: EngineStatus = {
  engineId: "none",
  engineName: "No engine",
  version: null,
  license: null,
  state: "notInstalled",
  reason: "No media engine is bundled in this build.",
  capabilities: {
    cameraCapture: false, displayCapture: false, windowCapture: false, gameCapture: false, audioInput: false,
    audioOutputCapture: false, applicationAudioCapture: false, browser: false, rtmpOutput: false, recording: false, replayBuffer: false,
    hardwareEncoders: [],
    videoEncoders: [],
  },
};

export const READY_ENGINE: EngineStatus = {
  engineId: "libobs",
  engineName: "libobs 30.2.3",
  version: "30.2.3",
  license: "GPL-2.0-or-later",
  state: "ready",
  capabilities: {
    cameraCapture: true, displayCapture: true, windowCapture: true, gameCapture: false, audioInput: true,
    audioOutputCapture: true, applicationAudioCapture: false, browser: true, rtmpOutput: true, recording: true, replayBuffer: true,
    hardwareEncoders: ["jim_nvenc"],
    videoEncoders: ["jim_nvenc", "obs_x264"],
  },
};

const clone = <T,>(v: T): T => structuredClone(v);
const DEFAULT_A = { volumeDb: 0, muted: false, monitoring: "off" as const, tracks: 1 };
const DEFAULT_T: Transform = { fit: true, x: 0, y: 0, scaleX: 1, scaleY: 1, rotation: 0, cropLeft: 0, cropTop: 0, cropRight: 0, cropBottom: 0 };
const ITEM_NAMES: Record<SourceSpec["kind"], string> = {
  colorFill: "Colour", mediaFile: "Media", display: "Display capture", camera: "Camera", microphone: "Microphone", desktopAudio: "Desktop audio", image: "Image", overlay: "Overlay",
  gameCapture: "Game capture", windowCapture: "Window capture", applicationAudio: "Application audio", browser: "Web page",
};
let seq = 0;

function validateWorkflow(input: import("../lib/types").WorkflowInput, all: import("../lib/types").Workflow[], except: string | null) {
  const bad = (message: string) => {
    throw new BackendError({ code: "validation", message });
  };
  if (!input.name.trim()) bad("Workflow names must be 1–80 characters.");
  if (all.some((w) => w.id !== except && w.name.toLowerCase() === input.name.trim().toLowerCase())) throw new BackendError({ code: "conflict", message: `A workflow named "${input.name.trim()}" already exists.` });
  if (input.actions.length === 0) bad("Add at least one step.");
  if (input.trigger.type === "chatCommand" && !/^!?[A-Za-z0-9_]{1,30}$/.test(input.trigger.command.trim())) bad("Commands are 1–30 letters, digits or _, like !raidmode.");
  if (input.trigger.type === "hotkey" && !/\+/.test(input.trigger.accelerator)) bad("A hotkey needs at least one modifier (Ctrl, Alt, Shift…) and a key, e.g. Ctrl+Shift+B.");
  if (input.trigger.type === "voiceCommand") {
    if (input.trigger.phrases.filter((p) => p.trim()).length === 0) bad("Add at least one phrase to say.");
    if (input.trigger.phrases.some((p) => /\d/.test(p))) bad('Write numbers as words ("two"), or use {number} for any number.');
  }
  for (const a of input.actions) if (a.type === "switchScene" && !a.sceneId) bad("Choose a scene to switch to.");
}

export const pluginManifest = (m: Partial<import("../lib/types").PluginManifest> & { id: string; name: string }): import("../lib/types").PluginManifest => ({
  version: "1.0.0",
  author: "Rogue Infinite",
  description: "",
  homepage: null,
  main: "main.js",
  apiVersion: 1,
  permissions: [],
  network: [],
  settings: [],
  actions: [],
  triggers: [],
  widgets: [],
  ...m,
});

const EXAMPLE_PLUGINS: Record<string, import("../lib/types").PluginManifest> = {
  "dice-roller": pluginManifest({
    id: "app.roguestudio.dice",
    name: "Dice roller",
    description: "Viewers type !roll.",
    permissions: ["events:chat", "chat:send"],
    settings: [{ key: "command", label: "Chat command", type: "text", default: "roll", help: "Without the !", options: [] }],
    actions: [{ id: "roll", label: "Roll dice", description: "", params: [{ key: "sides", label: "Sides", type: "number", default: 6, help: "", options: [], min: 2, max: 1000 }] }],
    triggers: [{ id: "natural20", label: "Someone rolled a natural 20", description: "", fields: ["user"] }],
  }),
  "chat-poll": pluginManifest({
    id: "app.roguestudio.poll",
    name: "Chat poll",
    description: "Polls in chat.",
    permissions: ["events:chat", "chat:send", "overlays:send"],
    widgets: [{ id: "poll", name: "Poll", html: "widget/poll.html", css: null, js: "widget/poll.js", width: 640, height: 320 }],
  }),
  weather: pluginManifest({
    id: "app.roguestudio.weather",
    name: "Weather",
    description: "Weather from Open-Meteo.",
    permissions: ["events:chat", "chat:send", "network"],
    network: ["api.open-meteo.com"],
    settings: [
      { key: "city", label: "Your city", type: "text", default: "London", help: "", options: [] },
      { key: "apiKey", label: "API key", type: "secret", help: "", options: [] },
    ],
  }),
};
const PERMISSIONS = [
  { key: "events:chat", description: "Read chat messages from your connected chats", risk: "medium" as const },
  { key: "events:alerts", description: "See follows, subscriptions, cheers, raids and other alerts", risk: "low" as const },
  { key: "events:stream", description: "Know when you go live, record or switch scenes", risk: "low" as const },
  { key: "chat:send", description: "Send chat messages as you (or your bot)", risk: "high" as const },
  { key: "scenes:read", description: "See the names of your scenes and sources", risk: "low" as const },
  { key: "scenes:control", description: "Switch scenes and show or hide sources", risk: "high" as const },
  { key: "recording:control", description: "Start and stop recording and save replays", risk: "high" as const },
  { key: "variables:read", description: "Read automation variables", risk: "low" as const },
  { key: "variables:write", description: "Change automation variables", risk: "medium" as const },
  { key: "overlays:send", description: "Send data to its own overlay widgets", risk: "low" as const },
  { key: "network", description: "Connect to websites on the internet", risk: "high" as const },
];

const VOICE_LANGUAGES = [
  { code: "en-us", name: "English", model: "vosk-model-small-en-us-0.15", sizeBytes: 41205931, defaultWakeWord: "rogue" },
  { code: "es", name: "Español", model: "vosk-model-small-es-0.42", sizeBytes: 39817833, defaultWakeWord: "estudio" },
  { code: "nl", name: "Nederlands", model: "vosk-model-small-nl-0.22", sizeBytes: 40441176, defaultWakeWord: "studio" },
];
const EN_NUMBERS = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
const normalizePhrase = (s: string) =>
  s
    .toLowerCase()
    .replace(/\{number\}/g, " {number} ")
    .replace(/[^\p{L}\p{N}'{}\- ]/gu, " ")
    .split(/\s+/)
    .filter(Boolean)
    .join(" ");

export interface MemoryBackendOptions {
  onboardingCompleted?: boolean;
  engineReady?: boolean;
  /** Overrides engine capabilities, e.g. to act like a Windows machine with game capture. */
  capabilities?: Partial<EngineStatus["capabilities"]>;
  startupError?: { code: string; message: string };
  /** Updates: whether the build has an update key, and what a check finds. */
  backup?: { online?: boolean; person?: string; problem?: string; signedOut?: boolean; list?: import("../lib/types").OnlineBackup[]; ahead?: import("../lib/types").ComingUpItem[]; summary?: Partial<import("../lib/types").BackupSummary> };
  updates?: { configured?: boolean; available?: import("../lib/types").UpdateAvailable | null; checkError?: string };
  /** Crash reports already on disk (newest first), and whether one is unseen. */
  crashes?: { reports: { summary: import("../lib/types").CrashSummary; text: string }[]; unseen?: boolean; canReport?: boolean };
  /** Plugin packages a test can "choose" in the file picker, by path. */
  pluginFiles?: Record<string, import("../lib/types").PluginManifest>;
  /** Voice: whether the speech library is present, installed models, words the "model" knows. */
  voice?: { library?: boolean; installed?: string[]; unknownWords?: string[] };
}

export function createMemoryBackend(opts: MemoryBackendOptions = {}) {
  const first: Profile = { id: "p-default", name: "Default", settings: clone(TEMPLATES[1].settings), createdAt: 1, updatedAt: 1 };
  const integrationField = (key: string, label: string, kind: import("../lib/types").IntegrationField["kind"], extra: Partial<import("../lib/types").IntegrationField> = {}): import("../lib/types").IntegrationField => ({ key, label, help: "", kind, required: true, default: "", options: [], ...extra });
  const integration = (service: import("../lib/types").IntegrationId, name: string, fields: import("../lib/types").IntegrationField[], hasSignIn = false): import("../lib/types").IntegrationInfo => ({
    service,
    name,
    enabled: false,
    status: { state: "off" },
    fields,
    options: Object.fromEntries(fields.filter((f) => f.kind !== "secret").map((f) => [f.key, f.default])),
    secretsSet: [],
    hasSignIn,
    signIn: null,
  });
  const backupSummary: import("../lib/types").BackupSummary = {
    createdAt: 1_766_000_000_000,
    app: "0.1.0",
    collections: 1,
    scenes: 3,
    profiles: 2,
    destinations: 1,
    overlays: 4,
    workflows: 0,
    commands: 12,
    viewers: false,
    missingPlugins: [],
    ...opts.backup?.summary,
  };
  const db = {
    integrations: {
      services: [
        integration("pulsoid", "Pulsoid", [integrationField("clientId", "Client ID", "text", { required: false }), integrationField("token", "Access token", "secret")], true),
        integration("hypeRate", "HypeRate", [integrationField("deviceId", "HypeRate ID", "text"), integrationField("apiKey", "API key", "secret")]),
        integration("crowdControl", "Crowd Control", [integrationField("appId", "Application ID", "text"), integrationField("when", "Announce an effect", "select", { default: "request", options: [["request", "When a viewer sends it"], ["success", "When the game has run it"]] })], true),
        integration("streamlabs", "Streamlabs", [integrationField("token", "Socket API token", "secret")]),
        integration("streamElements", "StreamElements", [integrationField("token", "JWT token", "secret")]),
        integration("tiltify", "Tiltify", [integrationField("campaign", "Campaign", "text"), integrationField("clientId", "Client ID", "text"), integrationField("clientSecret", "Client secret", "secret")]),
        integration("donorDrive", "Extra Life / DonorDrive", [integrationField("id", "Fundraising page or ID", "text")]),
        integration("streamerBot", "Streamer.bot", [integrationField("host", "Address", "text", { default: "127.0.0.1" }), integrationField("port", "Port", "port", { default: "8080" })]),
        integration("vtubeStudio", "VTube Studio", [integrationField("port", "Port", "port", { default: "8001" })]),
        integration("discord", "Discord", [integrationField("webhook", "Webhook address", "secret")]),
      ],
      secrets: {} as Record<string, string>,
      catalogs: {} as Partial<Record<import("../lib/types").IntegrationId, import("../lib/types").IntegrationCatalog>>,
      heartRate: null as number | null,
      charity: null as import("../lib/types").IntegrationsOverview["charity"],
      recent: [] as import("../lib/types").IntegrationEvent[],
      tests: [] as string[],
      listeners: [] as (() => void)[],
    },
    streamDeck: { controllers: [], pairing: null, supported: true, installs: 0, listeners: [] } as import("../lib/types").StreamDeckOverview & { installs: number; listeners: (() => void)[] },
    settings: {
      uiMode: "beginner",
      activeProfileId: first.id,
      onboardingCompleted: opts.onboardingCompleted ?? true,
      lastSection: "overview",
      reduceMotion: false,
      activeCollectionId: "c1",
      activeSceneId: "s1",
      transition: { kind: "fade", durationMs: 300, stingerPath: null, stingerPointMs: 500 },
      voice: { enabled: false, language: "en-us", mode: "wakeWord", wakeWord: "rogue", pushToTalk: "F9", device: null, minConfidence: 0.6 },
      checkUpdates: true,
    } as AppSettings,
    backup: {
      online: opts.backup?.online ?? false,
      person: opts.backup?.person ? { sub: "p1", name: opts.backup.person } : null,
      /** The next thing that's asked goes wrong with this. */
      problem: opts.backup?.problem ?? null,
      /** Rogue ID ended the sign-in without this computer knowing yet. */
      signedOut: opts.backup?.signedOut ?? false,
      list: opts.backup?.list ?? [],
      ahead: opts.backup?.ahead ?? null,
      opened: [] as string[],
      files: [] as { viewers: boolean }[],
      restored: [] as string[],
      waiting: null as null | { back: (name: string) => void; stop: () => void },
    },
    updates: {
      configured: opts.updates?.configured ?? false,
      available: null as import("../lib/types").UpdateAvailable | null,
      next: opts.updates?.available ?? null,
      checkError: opts.updates?.checkError ?? null,
      lastChecked: null as number | null,
      installed: false,
      availableListeners: [] as ((u: import("../lib/types").UpdateAvailable) => void)[],
    },
    crashes: {
      reports: opts.crashes?.reports ?? [],
      unseen: opts.crashes?.unseen ?? false,
      canReport: opts.crashes?.canReport ?? false,
      reported: [] as string[],
      openedFolder: 0,
    },
    plugins: {
      installed: [] as import("../lib/types").PluginInfo[],
      inspected: null as import("../lib/types").PluginManifest | null,
      files: opts.pluginFiles ?? {},
      logs: {} as Record<string, import("../lib/types").PluginLogLine[]>,
      secrets: {} as Record<string, string>,
    },
    voice: {
      library: opts.voice?.library ?? true,
      installed: new Set(opts.voice?.installed ?? []),
      unknown: new Set(opts.voice?.unknownWords ?? []),
      heard: [] as import("../lib/types").HeardEntry[],
      download: null as import("../lib/types").VoiceDownload | null,
      statusListeners: [] as ((s: import("../lib/types").VoiceStatus) => void)[],
      heardListeners: [] as ((h: import("../lib/types").HeardEntry) => void)[],
    },
    studioScene: null as string | null,
    recording: null as null | { path: string; polls: number },
    /** What was opened outside the program. */
    opened: [] as string[],
    mixer: [] as SceneItem[],
    streamInfo: [] as import("../lib/types").StreamInfo[],
    streamInfoSet: [] as [string, string | null, string | null][],
    /** No device gives sound. */
    silent: false,
    /** Channels of a sound program, next to the standard output. */
    outputs: [] as string[],
    /** Ids of layers whose file is gone. */
    missing: [] as string[],
    history: [] as import("../lib/types").RecordingEntry[],
    replay: null as null | { saved: string[] },
    destinations: [] as import("../lib/types").Destination[],
    /** Stand-in for the OS keychain: keys never appear in Destination objects. */
    keys: new Map<string, string>(),
    live: new Map<string, { polls: number; reconnects: number }>(),
    sessions: [] as import("../lib/types").StreamSession[],
    liveStartedAt: 0,
    bot: {
      platforms: Object.fromEntries(
        (["twitch", "youtube", "kick", "facebook"] as const).map((id) => [
          id,
          {
            settings: { clientId: "", channel: "", login: null, userId: null, autoConnect: false, extra: {} } as import("../lib/types").PlatformSettings,
            signedIn: false,
            secret: null as string | null,
            chatState: { state: "stopped", error: null } as import("../lib/types").ChatState,
            signIn: { state: "idle" } as import("../lib/types").SignIn,
          },
        ]),
      ) as Record<import("../lib/types").ChatPlatform, { settings: import("../lib/types").PlatformSettings; signedIn: boolean; secret: string | null; chatState: import("../lib/types").ChatState; signIn: import("../lib/types").SignIn }>,
      commands: [] as import("../lib/types").BotCommand[],
      timers: [] as import("../lib/types").BotTimer[],
      moderation: {
        terms: { enabled: false, action: { kind: "timeout", seconds: 600 }, exempt: "moderator" },
        blockedTerms: [],
        links: { enabled: false, action: { kind: "warn" }, exempt: "subscriber" },
        allowedDomains: ["twitch.tv", "youtube.com"],
        permitSeconds: 60,
        caps: { enabled: false, action: { kind: "warn" }, exempt: "vip" },
        capsMinLength: 15,
        capsMaxPercent: 70,
        warning: "{user}, please don't post {reason}.",
      } as import("../lib/types").ModerationConfig,
      loyalty: { enabled: false, pointsName: "points", command: "points", pointsPerInterval: 10, intervalMinutes: 10, activeMinutes: 15, onlyWhenLive: true } as import("../lib/types").LoyaltyConfig,
      points: [] as import("../lib/types").PointsBalance[],
      giveaways: [] as import("../lib/types").Giveaway[],
      log: [] as import("../lib/types").ChatLogEntry[],
      said: [] as [string, string][],
      opened: [] as string[],
    },
    automation: {
      workflows: [] as import("../lib/types").Workflow[],
      runs: [] as import("../lib/types").RunRecord[],
      vars: {} as Record<string, string>,
      secrets: {} as Record<string, string>,
      sceneListeners: [] as (() => void)[],
      overlayListeners: [] as ((id: string) => void)[],
    },
    windows: [
      { id: "Minecraft 1.21:GLFW30:javaw.exe", name: "[javaw.exe]: Minecraft 1.21", kind: "window" as const, isDefault: false },
      { id: "Spotify Premium:Chrome_WidgetWin_0:Spotify.exe", name: "[Spotify.exe]: Spotify Premium", kind: "window" as const, isDefault: false },
    ],
    overlays: {
      list: [] as import("../lib/types").Overlay[],
      saves: 0,
      testAlerts: [] as [string | null, string][],
      cleared: 0,
      nextPick: null as string | null,
      runtime: { server: null, serverError: null, fonts: ["Arial", "Inter", "Roboto"], canvas: [1920, 1080] } as import("../lib/types").OverlayRuntime,
    },
    collections: [
      {
        id: "c1",
        name: "Default",
        scenes: [
          {
            id: "s1",
            name: "Scene 1",
            folder: null,
            items: [
              { id: "i1", name: "Display capture", source: { kind: "display", deviceId: null }, visible: true, locked: false, transform: { ...DEFAULT_T }, audio: { ...DEFAULT_A }, filters: [], folder: null },
              { id: "i2", name: "Microphone", source: { kind: "microphone", deviceId: null }, visible: true, locked: false, transform: { ...DEFAULT_T }, audio: { ...DEFAULT_A }, filters: [], folder: null },
            ],
          },
        ],
      },
    ] as Collection[],
    profiles: [first] as Profile[],
    selfTestOk: true,
    engine: (() => {
      const e = clone(opts.engineReady ? READY_ENGINE : ENGINE);
      Object.assign(e.capabilities, opts.capabilities ?? {});
      return e;
    })(),
    previewOn: false,
    fileDrop: null as Parameters<import("../lib/backend").Backend["onFileDrop"]>[0] | null,
    exported: null as string | null,
    stream: null as null | { request: import("../lib/types").StartStreamRequest; polls: number },
    lastStream: null as null | import("../lib/types").StartStreamRequest,
  };

  const fail = (code: string, message: string) => {
    throw new BackendError({ code, message });
  };
  const find = (id: string) => db.profiles.find((p) => p.id === id) ?? fail("not_found", "Profile was not found.");
  const checkName = (name: string, except?: string) => {
    const n = name.trim();
    if (!n) fail("validation", "Profile name cannot be empty.");
    if (db.profiles.some((p) => p.id !== except && p.name.toLowerCase() === n.toLowerCase()))
      fail("conflict", `A profile named "${n}" already exists.`);
    return n;
  };
  const sorted = () => clone([...db.profiles].sort((a, b) => a.name.localeCompare(b.name)));
  const coll = () => db.collections.find((c) => c.id === db.settings.activeCollectionId)!;
  const sceneOf = (id: string) => coll().scenes.find((x) => x.id === id) ?? fail("not_found", "Scene was not found.");
  const itemOf = (id: string): [SceneItem, string] => {
    const channel = db.mixer.find((c) => c.id === id);
    if (channel) return [channel, ""];
    for (const sc of coll().scenes) {
      const it = sc.items.find((i) => i.id === id);
      if (it) return [it, sc.id];
    }
    return fail("not_found", "Source was not found.");
  };
  const sceneName = (name: string, except?: string) => {
    const n = name.trim();
    if (!n) fail("validation", "Scene name cannot be empty.");
    if (coll().scenes.some((x) => x.id !== except && x.name.toLowerCase() === n.toLowerCase())) fail("conflict", `A scene named "${n}" already exists in this collection.`);
    return n;
  };
  const state = (): ScenesState => ({
    collections: db.collections.map(({ id, name }) => ({ id, name })),
    collection: clone(coll()),
    activeSceneId: db.settings.activeSceneId!,
    mixer: clone(db.mixer),
    studioSceneId: db.studioScene,
    engineWarning: null,
  });

  const voiceTargets = () => {
    const v = db.settings.voice;
    const wake = v.mode === "wakeWord" ? normalizePhrase(v.wakeWord) : "";
    const targets = new Map<string, { id: string; number: number | null }[]>();
    for (const w of db.automation.workflows) {
      if (!w.enabled || w.trigger.type !== "voiceCommand") continue;
      for (const raw of w.trigger.phrases) {
        const p = normalizePhrase(raw);
        if (!p || p.split(" ").some((x) => db.voice.unknown.has(x))) continue;
        const variants: [string, number | null][] = p.includes("{number}") ? EN_NUMBERS.map((n, i) => [p.replace("{number}", n), i]) : [[p, null]];
        for (const [text, number] of variants) {
          const full = wake ? `${wake} ${text}` : text;
          targets.set(full, [...(targets.get(full) ?? []), { id: w.id, number }]);
        }
      }
    }
    return targets;
  };
  const voiceOverview = (): import("../lib/types").VoiceOverview => {
    const v = db.settings.voice;
    const lang = VOICE_LANGUAGES.find((l) => l.code === v.language) ?? VOICE_LANGUAGES[0];
    const phrases = voiceTargets().size;
    const status: import("../lib/types").VoiceStatus = !v.enabled
      ? { state: "off", message: "", microphone: "", phrases: 0, talking: false }
      : !db.voice.library
        ? { state: "noLibrary", message: "Voice recognition isn't included in this build.", microphone: "", phrases: 0, talking: false }
        : !db.voice.installed.has(v.language)
          ? { state: "noModel", message: `Download the ${lang.name} voice model to start.`, microphone: "", phrases: 0, talking: false }
          : phrases === 0
            ? { state: "noPhrases", message: "Add a workflow with a Voice command trigger.", microphone: "", phrases: 0, talking: false }
            : { state: "listening", message: v.mode === "wakeWord" ? `Say "${normalizePhrase(v.wakeWord)} …"` : v.mode === "pushToTalk" ? `Hold ${v.pushToTalk} and speak` : "Listening for your phrases", microphone: "USB Microphone", phrases, talking: false };
    return clone({
      settings: v,
      status,
      heard: db.voice.heard,
      problems: [],
      languages: VOICE_LANGUAGES.map((l) => ({ ...l, url: `https://alphacephei.com/vosk/models/${l.model}.zip`, sha256: "0".repeat(64), installed: db.voice.installed.has(l.code) })),
      download: db.voice.download,
      level: status.state === "listening" ? 0.2 : 0,
      libraryAvailable: db.voice.library,
    });
  };
  /** Test helper: the recognizer heard this text. */
  const hearVoice = async (text: string) => {
    if (voiceOverview().status.state !== "listening") return;
    const hits = voiceTargets().get(normalizePhrase(text)) ?? [];
    const ran: string[] = [];
    for (const h of hits) {
      const w = db.automation.workflows.find((x) => x.id === h.id)!;
      for (const a of w.actions) {
        if (a.type === "setVariable") {
          const val = a.value.replace("{number}", String(h.number ?? ""));
          db.automation.vars[a.name] = a.op === "add" ? String(Number(db.automation.vars[a.name] ?? 0) + Number(val)) : val;
        }
      }
      ran.push(w.name);
    }
    const entry = { atMs: Date.now(), text: normalizePhrase(text), ran, note: ran.length ? "" : "Not a whole command." };
    db.voice.heard.unshift(entry);
    db.voice.heardListeners.forEach((f) => f(entry));
  };

  const backend: Backend = {
    async getBootstrap() {
      return {
        app: {
          name: "Rogue Studio", version: "0.1.0", os: "windows", arch: "x86_64", schemaVersion: 1,
          paths: { dataDir: "C:\\data", database: "C:\\data\\rogue-studio.db", logFile: null, defaultRecordingDir: "C:\\Videos" },
        },
        startupError: opts.startupError ?? null,
        settings: opts.startupError ? null : clone(db.settings),
        profiles: opts.startupError ? [] : sorted(),
        engine: clone(db.engine),
      };
    },
    async updateAppSettings(patch) {
      db.settings = { ...db.settings, ...patch };
      return clone(db.settings);
    },
    async listProfiles() {
      return sorted();
    },
    async createProfile(name, template: ProfileTemplateId) {
      const p: Profile = {
        id: `p-${++seq}`,
        name: checkName(name),
        settings: clone(TEMPLATES.find((t) => t.id === template)!.settings),
        createdAt: Date.now(),
        updatedAt: Date.now(),
      };
      db.profiles.push(p);
      return clone(p);
    },
    async renameProfile(id, name) {
      const p = find(id);
      p.name = checkName(name, id);
      return clone(p);
    },
    async duplicateProfile(id, name) {
      const src = find(id);
      const p: Profile = { ...clone(src), id: `p-${++seq}`, name: checkName(name) };
      db.profiles.push(p);
      return clone(p);
    },
    async deleteProfile(id) {
      find(id);
      if (db.profiles.length <= 1) fail("conflict", "Rogue Studio needs at least one profile.");
      db.profiles = db.profiles.filter((p) => p.id !== id);
      if (db.settings.activeProfileId === id) db.settings.activeProfileId = sorted()[0].id;
      return { settings: clone(db.settings), profiles: sorted() };
    },
    async setActiveProfile(id) {
      find(id);
      db.settings.activeProfileId = id;
      return clone(db.settings);
    },
    async updateProfileSettings(id, settings) {
      const p = find(id);
      const v = settings.video;
      if (v.outputWidth % 2 || v.outputHeight % 2) fail("validation", "Output resolution must use even numbers.");
      if (v.outputWidth > v.baseWidth || v.outputHeight > v.baseHeight) fail("validation", "Output resolution cannot be larger than the canvas.");
      p.settings = clone(settings);
      return clone(p);
    },
    async listProfileTemplates() {
      return clone(TEMPLATES);
    },
    async getEngineStatus() {
      return clone(db.engine);
    },
    async listDevices(kind) {
      if (db.engine.state !== "ready") return fail("engine", "No media engine is bundled in this build.");
      if (kind === "display") return [{ id: "0", name: "Display 1 (1920×1080)", kind, isDefault: true }];
      if (kind === "microphone") return [{ id: "default", name: "Default microphone", kind, isDefault: true }];
      if (kind === "window") return clone(db.windows);
      if (kind === "audioOutput") return db.outputs.map((name) => ({ id: `{${name}}`, name, kind, isDefault: false }));
      return [];
    },
    async startStream(request) {
      if (db.engine.state !== "ready") fail("engine", "No media engine is available.");
      if (!/^rtmps?:\/\/[^/\s]+/i.test(request.serverUrl)) fail("validation", "Server URL must start with rtmp:// or rtmps://.");
      if (!request.streamKey) fail("validation", "Enter a stream key.");
      if (db.stream) fail("conflict", "A stream is already running.");
      db.stream = { request: clone(request), polls: 0 };
      db.lastStream = clone(request);
    },
    async stopStream() {
      db.stream = null;
    },
    async getStreamStats(): Promise<OutputStats> {
      const base = { videoEncoder: null, totalBytes: 0, totalFrames: 0, droppedFrames: 0, bitrateKbps: null, connectTimeMs: null, uptimeMs: null, encoderShared: false };
      if (!db.stream) return { state: "idle", ...base };
      db.stream.polls++;
      if (db.stream.polls === 1) return { state: "connecting", ...base, videoEncoder: "jim_nvenc" };
      const n = db.stream.polls;
      return { state: "live", ...base, videoEncoder: "jim_nvenc", totalBytes: n * 560000, totalFrames: n * 60, droppedFrames: 2, bitrateKbps: db.stream.request.videoBitrateKbps * 0.98, uptimeMs: n * 1000 };
    },
    onEngineStatus() {
      return () => {};
    },
    async getAudioLevels() {
      const sc = coll().scenes.find((x) => x.id === db.settings.activeSceneId)!;
      return [...db.mixer, ...sc.items]
        .filter((i) => !db.silent && ["microphone", "desktopAudio", "mediaFile", "browser"].includes(i.source.kind))
        .map((i) => ({ id: i.id, muted: i.audio.muted, peakDb: [-12 + i.audio.volumeDb, -14 + i.audio.volumeDb], magnitudeDb: [-20 + i.audio.volumeDb, -22 + i.audio.volumeDb] }));
    },
    async setPreview(enabled) {
      if (db.engine.state !== "ready") fail("engine", "No media engine is available.");
      db.previewOn = enabled;
    },
    previewUrl(nonce) {
      return db.previewOn ? `data:image/gif;base64,R0lGODlhAQABAAAAACw=#${nonce}` : null;
    },
    async setStudioMode(enabled) {
      db.studioScene = enabled ? db.settings.activeSceneId : null;
      return state();
    },
    async setStudioScene(id) {
      sceneOf(id);
      db.studioScene = id;
      return state();
    },
    async studioTransition() {
      if (!db.studioScene) fail("conflict", "Studio mode is off.");
      db.settings.activeSceneId = db.studioScene;
      return state();
    },
    studioPreviewUrl(nonce) {
      return db.studioScene ? `data:image/gif;base64,R0lGODlhAQABAAAAACw=#s${nonce}` : null;
    },
    async startRecording() {
      if (db.engine.state !== "ready") fail("engine", "No media engine is available.");
      if (db.recording) fail("conflict", "Already recording.");
      const path = `/videos/Rogue Studio ${db.history.length + 1}.mp4`;
      db.recording = { path, polls: 0 };
      db.history.unshift({ id: `r-${++seq}`, kind: "recording", path, container: "fragmentedMp4", width: 1920, height: 1080, fps: "30", startedAt: Date.now(), endedAt: null, bytes: 0, error: null, fileExists: true });
      return { path, warning: null };
    },
    async stopRecording() {
      db.recording = null;
      if (db.history[0]) Object.assign(db.history[0], { endedAt: Date.now(), bytes: 5_000_000 });
    },
    async getRecordingStatus() {
      if (!db.recording) return { state: "idle", path: null, bytes: 0, durationMs: 0, droppedFrames: 0 };
      db.recording.polls++;
      return { state: "recording", path: db.recording.path, bytes: db.recording.polls * 1_000_000, durationMs: db.recording.polls * 1000, droppedFrames: 0 };
    },
    async listRecordings() {
      return clone(db.history);
    },
    async openRecording(id, inFolder) {
      if (!db.history.find((h) => h.id === id)?.fileExists) fail("validation", "The file isn't there any more. It was moved, renamed or deleted.");
      db.opened.push(`${inFolder ? "folder" : "play"} ${id}`);
    },
    async openDownloadPage() {
      db.opened.push("download page");
    },
    async removeRecording(id) {
      db.history = db.history.filter((h) => h.id !== id);
      return clone(db.history);
    },
    async startReplayBuffer() {
      if (db.engine.state !== "ready") fail("engine", "No media engine is available.");
      db.replay = { saved: [] };
      return { active: true, maxSeconds: 30, saved: [], error: null };
    },
    async stopReplayBuffer() {
      db.replay = null;
    },
    async saveReplay() {
      if (!db.replay) fail("conflict", "Start the replay buffer first.");
      db.replay!.saved.push(`/videos/Replay ${db.replay!.saved.length + 1}.mkv`);
    },
    async getReplayStatus() {
      return db.replay ? { active: true, maxSeconds: 30, saved: [...db.replay.saved], error: null } : { active: false, maxSeconds: 0, saved: [], error: null };
    },
    async getScenes() {
      return state();
    },
    async createScene(name) {
      let n = name;
      if (!n) for (let i = 1; ; i++) if (!coll().scenes.some((x) => x.name === `Scene ${i}`)) { n = `Scene ${i}`; break; }
      coll().scenes.push({ id: `s-${++seq}`, name: sceneName(n!), folder: null, items: [] });
      return state();
    },
    async renameScene(id, name) {
      sceneOf(id).name = sceneName(name, id);
      return state();
    },
    async duplicateScene(id, name) {
      const src = sceneOf(id);
      coll().scenes.push({ id: `s-${++seq}`, name: sceneName(name), folder: src.folder, items: src.items.map((i) => ({ ...clone(i), id: `i-${++seq}` })) });
      return state();
    },
    async deleteScene(id) {
      sceneOf(id);
      if (coll().scenes.length <= 1) fail("conflict", "A scene collection needs at least one scene.");
      coll().scenes = coll().scenes.filter((x) => x.id !== id);
      if (db.settings.activeSceneId === id) db.settings.activeSceneId = coll().scenes[0].id;
      return state();
    },
    async reorderScenes(ids) {
      coll().scenes = ids.map((id) => sceneOf(id));
      return state();
    },
    async setActiveScene(id) {
      sceneOf(id);
      db.settings.activeSceneId = id;
      return state();
    },
    async addSceneItem(sceneId, source, name) {
      if (source.kind === "image" && !source.path.startsWith("/")) fail("validation", "Image path must be an absolute path.");
      sceneOf(sceneId).items.push({ id: `i-${++seq}`, name: name ?? ITEM_NAMES[source.kind], source: clone(source), visible: true, locked: false, transform: { ...DEFAULT_T }, audio: { ...DEFAULT_A }, filters: [], folder: null });
      return state();
    },
    async addMixerChannels(channels) {
      for (const { source, name } of channels) {
        if (db.mixer.some((c) => JSON.stringify(c.source) === JSON.stringify(source))) continue;
        db.mixer.push({ id: `c-${++seq}`, name, source: clone(source), visible: true, locked: false, transform: { ...DEFAULT_T }, audio: { ...DEFAULT_A }, filters: [], folder: null });
      }
      return state();
    },
    async updateSceneItem(id, patch) {
      const [it] = itemOf(id);
      const locked = patch.locked ?? it.locked;
      if (locked && (patch.transform || patch.source)) fail("conflict", "This source is locked. Unlock it to move or change it.");
      if (patch.audio && (patch.audio.volumeDb > 20 || patch.audio.volumeDb < -100)) fail("validation", "Volume must be between -100 dB and +20 dB.");
      if (patch.transform && (patch.transform.scaleX <= 0 || patch.transform.scaleY <= 0)) fail("validation", "Scale must be between 1% and 10,000%.");
      Object.assign(it, clone(patch));
      return state();
    },
    async removeSceneItem(id) {
      const [, sid] = itemOf(id);
      db.mixer = db.mixer.filter((c) => c.id !== id);
      if (!sid) return state();
      const sc = sceneOf(sid);
      sc.items = sc.items.filter((i) => i.id !== id);
      return state();
    },
    async reorderSceneItems(sceneId, ids) {
      const sc = sceneOf(sceneId);
      sc.items = ids.map((id) => sc.items.find((i) => i.id === id)!);
      return state();
    },
    async arrangeSceneItems(sceneId, placed) {
      const sc = sceneOf(sceneId);
      sc.items = placed.map((p) => ({ ...sc.items.find((i) => i.id === p.id)!, folder: p.folder }));
      return state();
    },
    async updateLayerFolder(sceneId, folder, patch) {
      for (const it of sceneOf(sceneId).items) if (it.folder === folder) Object.assign(it, patch);
      return state();
    },
    async getSceneLayout(sceneId) {
      const seen = sceneOf(sceneId).items.filter((i) => !["microphone", "desktopAudio", "applicationAudio"].includes(i.source.kind));
      return { width: 1920, height: 1080, layers: seen.map((i) => ({ id: i.id, width: 1000, height: 500 })), missing: db.missing.filter((id) => seen.some((i) => i.id === id)) };
    },
    async restoreSceneItems(sceneId, items) {
      sceneOf(sceneId).items = clone(items);
      return state();
    },
    async profileWaits() {
      return db.live.size > 0 || db.recording !== null;
    },
    async createCollection(name) {
      const id = `c-${++seq}`;
      db.collections.push({ id, name, scenes: [{ id: `s-${++seq}`, name: "Scene 1", folder: null, items: [] }] });
      db.settings.activeCollectionId = id;
      db.settings.activeSceneId = db.collections.at(-1)!.scenes[0].id;
      return state();
    },
    async renameCollection(id, name) {
      db.collections.find((c) => c.id === id)!.name = name;
      return state();
    },
    async deleteCollection(id) {
      if (db.collections.length <= 1) fail("conflict", "Rogue Studio needs at least one scene collection.");
      db.collections = db.collections.filter((c) => c.id !== id);
      db.settings.activeCollectionId = db.collections[0].id;
      db.settings.activeSceneId = db.collections[0].scenes[0].id;
      return state();
    },
    async setSceneFolder(id, folder) {
      sceneOf(id).folder = folder?.trim() || null;
      return state();
    },
    async exportCollection(id) {
      db.exported = JSON.stringify(db.collections.find((c) => c.id === id));
      return true;
    },
    async importCollection() {
      const id = `c-${++seq}`;
      db.collections.push({ id, name: "Imported", scenes: [{ id: `s-${++seq}`, name: "Live", folder: "Show", items: [] }] });
      db.settings.activeCollectionId = id;
      db.settings.activeSceneId = db.collections.at(-1)!.scenes[0].id;
      return state();
    },
    async setActiveCollection(id) {
      const c = db.collections.find((x) => x.id === id)!;
      db.settings.activeCollectionId = id;
      db.settings.activeSceneId = c.scenes[0].id;
      return state();
    },
    async listPlatforms() {
      return PLATFORMS;
    },
    async listDestinations() {
      return clone(db.destinations);
    },
    async createDestination(input, streamKey) {
      validateDestination(input);
      if (!streamKey.trim()) fail("validation", "Enter the stream key.");
      if (db.destinations.some((d) => d.name.toLowerCase() === input.name.trim().toLowerCase())) fail("conflict", `A destination named "${input.name}" already exists.`);
      const id = `d-${++seq}`;
      db.keys.set(id, streamKey.trim());
      db.destinations.push({ ...clone(input), name: input.name.trim(), id, hasKey: true });
      return clone(db.destinations);
    },
    async updateDestination(id, input, streamKey) {
      validateDestination(input);
      if (db.live.has(id)) fail("conflict", "Stop this destination before changing or removing it.");
      const i = db.destinations.findIndex((d) => d.id === id);
      if (streamKey?.trim()) db.keys.set(id, streamKey.trim());
      db.destinations[i] = { ...clone(input), id, hasKey: db.keys.has(id) };
      return clone(db.destinations);
    },
    async setDestinationEnabled(id, enabled) {
      db.destinations.find((d) => d.id === id)!.enabled = enabled;
      return clone(db.destinations);
    },
    async deleteDestination(id) {
      if (db.live.has(id)) fail("conflict", "Stop this destination before changing or removing it.");
      db.destinations = db.destinations.filter((d) => d.id !== id);
      db.keys.delete(id);
      return clone(db.destinations);
    },
    async goLive(ids) {
      if (db.engine.state !== "ready") fail("engine", "No media engine is available.");
      const chosen = db.destinations.filter((d) => (ids ? ids.includes(d.id) : d.enabled));
      if (!chosen.length) fail("validation", db.destinations.length ? "No destinations are switched on." : "Add a destination first (Destinations page).");
      const failures: [string, string][] = [];
      if (db.live.size === 0) db.liveStartedAt = Date.now();
      for (const d of chosen) {
        if (db.live.has(d.id)) continue;
        if (!db.keys.has(d.id)) failures.push([d.name, `${d.name} has no stream key saved.`]);
        else db.live.set(d.id, { polls: 0, reconnects: 0 });
      }
      if (db.live.size === 0) fail("engine", failures.map(([n, e]) => `${n}: ${e}`).join(" · "));
      return { status: liveStatus(), failures, engineWarning: null };
    },
    async endLive(ids) {
      for (const id of ids ?? [...db.live.keys()]) db.live.delete(id);
      return liveStatus();
    },
    async getLiveStatus() {
      return liveStatus();
    },
    async listStreamSessions() {
      return clone(db.sessions);
    },
    async deleteStreamSession(id) {
      db.sessions = db.sessions.filter((x) => x.id !== id);
      return clone(db.sessions);
    },
    async getBot() {
      return botOverview();
    },
    async botConnect(platform, channel) {
      const p = db.bot.platforms[platform];
      if (channel !== undefined) p.settings.channel = channel.trim();
      const c = p.settings.channel.replace(/^#/, "").toLowerCase();
      if (platform === "youtube" && !p.signedIn) fail("validation", "Sign in with YouTube first. YouTube has no read-only chat access without signing in.");
      if (platform === "facebook" && !p.settings.extra.pageId) fail("validation", "Sign in with Facebook and choose a Page first.");
      if ((platform === "twitch" || platform === "kick") && !/^[a-z0-9_-]{3,25}$/.test(c)) fail("validation", platform === "kick" ? "Enter a Kick channel name." : "Enter a Twitch channel name (letters, digits or _).");
      p.settings.channel = c;
      p.chatState = { state: "joined", readOnly: !p.signedIn };
      botLog("notice", null, `Joined ${platform} chat${p.signedIn ? "" : " read-only"}.`, null, platform);
      return botOverview();
    },
    async botDisconnect(platform) {
      db.bot.platforms[platform].chatState = { state: "stopped", error: null };
      return botOverview();
    },
    async getChatLog(after) {
      const pick = <K extends "chatState" | "signIn">(k: K) => Object.fromEntries(Object.entries(db.bot.platforms).map(([id, p]) => [id, clone(p[k])]));
      return { entries: clone(db.bot.log.filter((e) => e.seq > after)), states: pick("chatState") as never, signIn: pick("signIn") as never };
    },
    async botSay(text, platform) {
      const targets = (platform ? [platform] : (Object.keys(db.bot.platforms) as import("../lib/types").ChatPlatform[])).filter((id) => {
        const cs = db.bot.platforms[id].chatState;
        return cs.state === "joined" && !cs.readOnly;
      });
      if (!targets.length) fail("engine", platform ? "The bot is connected read-only. Sign in so it can reply." : "No chat is connected with sign-in.");
      for (const t of targets) db.bot.said.push([t, text]);
      botLog("bot", null, text, null, platform ?? null);
    },
    async getStreamInfo() {
      return clone(db.streamInfo);
    },
    async searchStreamCategories(_, query) {
      return [{ id: "1", name: "Just Chatting" }, { id: "2", name: "Rust" }].filter((c) => c.name.toLowerCase().includes(query.toLowerCase()));
    },
    async setStreamInfo(platform, title, categoryId) {
      if (title && platform === "youtube" && title.length > 100) fail("validation", "YouTube takes titles up to 100 characters.");
      db.streamInfoSet.push([platform, title, categoryId]);
    },
    async botTestMessage(text, role) {
      botLog("test", `Test ${role}`, text, role);
      const name = text.trim().startsWith("!") ? text.trim().slice(1).split(/\s+/)[0].toLowerCase() : null;
      const cmd = db.bot.commands.find((c) => c.enabled && (c.name === name || c.aliases.includes(name ?? "")));
      if (cmd) {
        cmd.uses++;
        botLog("bot", null, `${cmd.response.replaceAll("{user}", `Test ${role}`).replaceAll("{count}", String(cmd.uses))}  (test, not sent)`);
      }
    },
    async botSetCredentials(platform, clientId, secret) {
      const id = clientId.trim();
      const ok = platform === "youtube" ? id.endsWith(".apps.googleusercontent.com") : platform === "facebook" ? /^\d{5,32}$/.test(id) : /^[A-Za-z0-9_-]{10,100}$/.test(id);
      if (!ok) fail("validation", platform === "youtube" ? "A Google client ID ends in .apps.googleusercontent.com." : "Check the client ID.");
      const p = db.bot.platforms[platform];
      p.settings.clientId = id;
      if (secret?.trim()) p.secret = secret.trim();
      return botOverview();
    },
    async botSetOption(platform, key, value) {
      const p = db.bot.platforms[platform];
      if (key === "channel") p.settings.channel = value;
      else if (key === "chatroomId" && !/^\d*$/.test(value)) fail("validation", "The chatroom number is digits only.");
      else p.settings.extra[key] = value;
      return botOverview();
    },
    async botStartSignIn(platform) {
      const p = db.bot.platforms[platform];
      if (!p.settings.clientId) fail("validation", "Enter the client ID first.");
      if ((platform === "youtube" || platform === "facebook") && !p.secret) fail("validation", platform === "youtube" ? "Enter the client secret too." : "Enter the client token too.");
      const uri = { twitch: "https://www.twitch.tv/activate?device-code=ABCD-EFGH", youtube: "https://www.google.com/device", facebook: "https://www.facebook.com/device", kick: "" }[platform];
      p.signIn = platform === "kick" ? { state: "browser", url: "https://id.kick.com/oauth/authorize?client_id=x" } : { state: "waiting", userCode: "ABCD-EFGH", verificationUri: uri, expiresAt: Date.now() + 1_800_000 };
      return clone(p.signIn);
    },
    async botCancelSignIn(platform) {
      db.bot.platforms[platform].signIn = { state: "idle" };
    },
    async botSignOut(platform) {
      const p = db.bot.platforms[platform];
      Object.assign(p, { signedIn: false, signIn: { state: "idle" } });
      p.settings.login = null;
      return botOverview();
    },
    async facebookChoosePage(pageId) {
      const p = db.bot.platforms.facebook;
      const s = p.signIn;
      const page = s.state === "choosePage" ? s.pages.find((x) => x.id === pageId) : undefined;
      if (!page) return fail("validation", "That Page is not in the list; sign in again.");
      Object.assign(p, { signedIn: true, signIn: { state: "done", login: page.name } });
      p.settings.login = page.name;
      p.settings.extra = { ...p.settings.extra, pageId: page.id, pageName: page.name };
      return botOverview();
    },
    async createBotCommand(input) {
      const name = checkCommand(input);
      db.bot.commands.push({ ...clone(input), name, aliases: input.aliases.map((a) => a.replace(/^!/, "").toLowerCase()), id: `cmd-${++seq}`, uses: 0 });
      return botOverview();
    },
    async updateBotCommand(id, input) {
      const name = checkCommand(input, id);
      const i = db.bot.commands.findIndex((c) => c.id === id);
      db.bot.commands[i] = { ...db.bot.commands[i], ...clone(input), name };
      return botOverview();
    },
    async deleteBotCommand(id) {
      db.bot.commands = db.bot.commands.filter((c) => c.id !== id);
      return botOverview();
    },
    async createBotTimer(input) {
      if (input.intervalMinutes < 1 || input.intervalMinutes > 1440) fail("validation", "The interval must be between 1 and 1,440 minutes.");
      db.bot.timers.push({ ...clone(input), id: `t-${++seq}` });
      return botOverview();
    },
    async updateBotTimer(id, input) {
      const i = db.bot.timers.findIndex((t) => t.id === id);
      db.bot.timers[i] = { ...clone(input), id };
      return botOverview();
    },
    async deleteBotTimer(id) {
      db.bot.timers = db.bot.timers.filter((t) => t.id !== id);
      return botOverview();
    },
    async setBotModeration(config) {
      if (config.capsMaxPercent < 1 || config.capsMaxPercent > 100) fail("validation", "Capitals: percentage 1-100, minimum length up to 500.");
      db.bot.moderation = clone(config);
      return botOverview();
    },
    async setBotLoyalty(config) {
      if (!config.pointsName.trim()) fail("validation", "The points name must be 1-30 characters.");
      db.bot.loyalty = clone(config);
      return botOverview();
    },
    async listBotPoints(search) {
      return clone(db.bot.points.filter((p) => !search || p.login.includes(search.toLowerCase())).sort((a, b) => b.points - a.points));
    },
    async setBotPoints(platform, userId, points, search) {
      db.bot.points.find((p) => p.platform === platform && p.userId === userId)!.points = points;
      return backend.listBotPoints(search);
    },
    async resetBotPoints() {
      db.bot.points = [];
      return [];
    },
    async startGiveaway(input) {
      if (db.bot.giveaways.some((g) => g.status === "open")) fail("conflict", "A giveaway is already open. Close it first.");
      if (!input.title.trim()) fail("validation", "The title must be 1-100 characters.");
      db.bot.giveaways.unshift({ ...clone(input), keyword: input.keyword.replace(/^!/, "").toLowerCase(), id: `g-${++seq}`, status: "open", createdAt: Date.now(), closedAt: null, entries: [] });
      return botOverview();
    },
    async closeGiveaway(id) {
      const g = db.bot.giveaways.find((x) => x.id === id)!;
      g.status = "closed";
      g.closedAt = Date.now();
      return clone(db.bot.giveaways);
    },
    async drawGiveaway(id) {
      const g = db.bot.giveaways.find((x) => x.id === id)!;
      const pool = g.entries.filter((e) => e.winnerRank == null);
      if (!pool.length) fail("validation", g.entries.length ? "Everyone who entered has already won." : "Nobody has entered yet.");
      pool[0].winnerRank = g.entries.filter((e) => e.winnerRank != null).length + 1;
      return clone(db.bot.giveaways);
    },
    async listGiveaways() {
      return clone(db.bot.giveaways);
    },
    async deleteGiveaway(id) {
      db.bot.giveaways = db.bot.giveaways.filter((g) => g.id !== id || g.status === "open");
      return clone(db.bot.giveaways);
    },
    async openExternal(url) {
      db.bot.opened.push(url);
    },
    async getAutomation() {
      const a = db.automation;
      return clone({ workflows: a.workflows, runs: [...a.runs].reverse(), vars: Object.entries(a.vars).sort(), unavailableHotkeys: [], running: [] });
    },
    async createWorkflow(input) {
      validateWorkflow(input, db.automation.workflows, null);
      db.automation.workflows.push({ ...clone(input), name: input.name.trim(), id: `wf${++seq}`, createdAt: Date.now(), updatedAt: Date.now() });
      db.voice.statusListeners.forEach((f) => f(voiceOverview().status));
      return this.getAutomation();
    },
    async updateWorkflow(id, input) {
      const i = db.automation.workflows.findIndex((w) => w.id === id);
      if (i < 0) throw new BackendError({ code: "notFound", message: "The workflow was not found." });
      validateWorkflow(input, db.automation.workflows, id);
      db.automation.workflows[i] = { ...db.automation.workflows[i], ...clone(input), name: input.name.trim(), updatedAt: Date.now() + i };
      db.voice.statusListeners.forEach((f) => f(voiceOverview().status));
      return this.getAutomation();
    },
    async setWorkflowEnabled(id, enabled) {
      const w = db.automation.workflows.find((x) => x.id === id);
      if (w) w.enabled = enabled;
      db.voice.statusListeners.forEach((f) => f(voiceOverview().status));
      return this.getAutomation();
    },
    async deleteWorkflow(id) {
      db.automation.workflows = db.automation.workflows.filter((w) => w.id !== id);
      db.voice.statusListeners.forEach((f) => f(voiceOverview().status));
      return this.getAutomation();
    },
    async runWorkflow(id) {
      const w = db.automation.workflows.find((x) => x.id === id);
      if (!w) throw new BackendError({ code: "notFound", message: "The workflow was not found." });
      const { ACTIONS } = await import("../features/automation/model");
      db.automation.runs.push({
        seq: db.automation.runs.length + 1,
        at: Date.now(),
        workflowId: w.id,
        workflowName: w.name,
        trigger: "Run now",
        outcome: { kind: "done" },
        steps: w.actions.map((a) => ({ action: ACTIONS.find((x) => x.type === a.type)?.label ?? String(a.type), ok: true, detail: "" })),
      });
      return this.getAutomation();
    },
    async setAutomationVar(name, value) {
      if (!/^[A-Za-z0-9_]{1,40}$/.test(name)) throw new BackendError({ code: "validation", message: "Variable names are 1–40 letters, digits or _." });
      db.automation.vars[name] = value;
      return this.getAutomation();
    },
    async deleteAutomationVar(name) {
      delete db.automation.vars[name];
      return this.getAutomation();
    },
    async clearAutomationRuns() {
      db.automation.runs = db.automation.runs.filter((r) => r.outcome.kind === "running");
      return this.getAutomation();
    },
    async workflowWebhook(id, regenerate) {
      if (regenerate || !db.automation.secrets[id]) db.automation.secrets[id] = `secret-${++seq}`;
      return { url: `http://127.0.0.1:7470/hook/${id}`, secret: db.automation.secrets[id] };
    },
    onScenesChanged(cb) {
      db.automation.sceneListeners.push(cb);
      return () => {
        db.automation.sceneListeners = db.automation.sceneListeners.filter((f) => f !== cb);
      };
    },
    async updateStatus() {
      const u = db.updates;
      return { configured: u.configured, currentVersion: "0.1.0", checkAutomatically: db.settings.checkUpdates, lastChecked: u.lastChecked, available: u.available, installing: false };
    },
    async backupOverview() {
      return { online: db.backup.online, person: db.backup.person };
    },
    async saveBackupFile(viewers) {
      if (db.backup.problem) throw new BackendError({ code: "validation", message: db.backup.problem });
      db.backup.files.push({ viewers });
      return true;
    },
    async lookAtBackupFile() {
      if (db.backup.problem) throw new BackendError({ code: "validation", message: db.backup.problem });
      return { path: "/home/me/my.json", summary: backupSummary };
    },
    async restoreBackupFile(path) {
      if (db.backup.problem) throw new BackendError({ code: "validation", message: db.backup.problem });
      db.backup.restored.push(path);
      await new Promise(() => {}); // the app starts again
    },
    async onlineSignIn() {
      const name = await new Promise<string>((back, no) => {
        db.backup.waiting = { back, stop: () => no(new BackendError({ code: "validation", message: "You didn't sign in. Nothing changed." })) };
      });
      db.backup.person = { sub: "p1", name };
      return this.backupOverview();
    },
    async onlineCancelSignIn() {
      db.backup.waiting?.stop();
    },
    async onlineSignOut() {
      db.backup.person = null;
      return this.backupOverview();
    },
    async onlineBackups() {
      if (db.backup.signedOut) {
        db.backup.person = null;
        throw new BackendError({ code: "validation", message: "You're signed out of Rogue ID. Sign in again." });
      }
      if (db.backup.problem) throw new BackendError({ code: "validation", message: db.backup.problem });
      return [...db.backup.list];
    },
    async saveBackupOnline() {
      if (db.backup.problem) throw new BackendError({ code: "validation", message: db.backup.problem });
      db.backup.list = [{ id: `b-${++seq}`, createdAt: Date.now(), bytes: 2_400_000, app: "0.1.0" }, ...db.backup.list].slice(0, 5);
      return [...db.backup.list];
    },
    async lookAtOnlineBackup() {
      return backupSummary;
    },
    async restoreOnlineBackup(id) {
      db.backup.restored.push(id);
      await new Promise(() => {});
    },
    async deleteOnlineBackup(id) {
      db.backup.list = db.backup.list.filter((b) => id !== null && b.id !== id);
      return [...db.backup.list];
    },
    async comingUp() {
      if (db.backup.signedOut) {
        db.backup.person = null;
        throw new BackendError({ code: "validation", message: "You're signed out of Rogue ID. Sign in again." });
      }
      if (db.backup.problem) throw new BackendError({ code: "validation", message: db.backup.problem });
      return { on: db.backup.ahead !== null, items: db.backup.ahead ?? [] };
    },
    async openComingUp(id) {
      db.backup.opened.push(id);
    },
    async checkForUpdates() {
      const u = db.updates;
      if (!u.configured) throw new BackendError({ code: "validation", message: "Updates aren't set up in this build." });
      if (u.checkError) throw new BackendError({ code: "validation", message: u.checkError });
      u.lastChecked = Date.now();
      u.available = u.next;
      return this.updateStatus();
    },
    async installUpdate() {
      if (!db.updates.available) throw new BackendError({ code: "validation", message: "Check for updates first." });
      db.updates.installed = true;
    },
    onUpdateAvailable(cb) {
      db.updates.availableListeners.push(cb);
      return () => {};
    },
    onUpdateProgress() {
      return () => {};
    },
    async crashReports() {
      const c = db.crashes;
      return clone({ reports: c.reports.map((r) => r.summary), notice: c.unseen ? (c.reports[0]?.summary ?? null) : null, folder: "/data/crash-reports", canReport: c.canReport });
    },
    async readCrashReport(id) {
      const r = db.crashes.reports.find((x) => x.summary.id === id);
      if (!r) throw new BackendError({ code: "validation", message: "That report no longer exists." });
      return r.text;
    },
    async deleteCrashReport(id) {
      db.crashes.reports = id === null ? [] : db.crashes.reports.filter((r) => r.summary.id !== id);
      return this.crashReports();
    },
    async dismissCrashNotice() {
      db.crashes.unseen = false;
    },
    async openCrashFolder() {
      db.crashes.openedFolder += 1;
    },
    async reportCrash(id) {
      db.crashes.reported.push(id);
    },
    async about() {
      return { version: "0.1.0", licence: "GNU General Public License, version 2 or later (version 3 for builds with voice recognition)", sourceUrl: null, os: "linux", arch: "x86_64", dataFolder: "/data" };
    },
    async legalText(which) {
      return which === "licence" ? "GNU GENERAL PUBLIC LICENSE\nVersion 2, June 1991" : "# Third-party notices\n\n| [tauri](https://github.com/tauri-apps/tauri) | 2.13.1 | Apache-2.0 OR MIT |";
    },
    async getIntegrations() {
      const { services, heartRate, charity, recent } = db.integrations;
      return clone({ services, heartRate, charity, recent });
    },
    async saveIntegration(service, options, secrets) {
      const s = db.integrations.services.find((x) => x.service === service)!;
      if (options.port !== undefined && !(Number(options.port) > 0 && Number(options.port) < 65536)) throw new BackendError({ code: "validation", message: "Port: enter a port from 1 to 65535." });
      s.options = { ...s.options, ...options };
      for (const [k, v] of Object.entries(secrets)) {
        s.secretsSet = s.secretsSet.filter((x) => x !== k);
        if (v === null) delete db.integrations.secrets[`${service}/${k}`];
        else {
          db.integrations.secrets[`${service}/${k}`] = v;
          s.secretsSet.push(k);
        }
      }
      return this.getIntegrations();
    },
    async setIntegrationEnabled(service, enabled) {
      const s = db.integrations.services.find((x) => x.service === service)!;
      s.enabled = enabled;
      const missing = s.fields.find((f) => f.kind === "secret" && f.required && !s.secretsSet.includes(f.key));
      s.status = !enabled ? { state: "off" } : missing ? { state: "failed", error: `${missing.label} is missing.` } : { state: "connected", detail: "" };
      return this.getIntegrations();
    },
    async integrationSignIn(service) {
      const s = db.integrations.services.find((x) => x.service === service)!;
      if (!s.options.clientId && !s.options.appId) throw new BackendError({ code: "validation", message: "Enter the Application ID first." });
      s.signIn = { state: "waiting", url: "https://example.com/approve", code: "AB-12" };
      return clone(s.signIn);
    },
    async integrationCancelSignIn(service) {
      db.integrations.services.find((x) => x.service === service)!.signIn = null;
      return this.getIntegrations();
    },
    async integrationSignOut(service) {
      const s = db.integrations.services.find((x) => x.service === service)!;
      s.secretsSet = s.secretsSet.filter((x) => x !== "token");
      return this.setIntegrationEnabled(service, false);
    },
    async integrationTest(service) {
      db.integrations.tests.push(service);
    },
    async integrationCatalog(service) {
      const c = db.integrations.catalogs[service];
      if (!c) throw new BackendError({ code: "engine", message: `${db.integrations.services.find((x) => x.service === service)!.name} is turned off (Integrations).` });
      return clone(c);
    },
    onIntegrationsChanged(cb) {
      db.integrations.listeners.push(cb);
      return () => {
        db.integrations.listeners = db.integrations.listeners.filter((x) => x !== cb);
      };
    },
    async getStreamDeck() {
      const { controllers, pairing, supported } = db.streamDeck;
      return clone({ controllers, pairing, supported });
    },
    async answerPairing(id, allow) {
      const p = db.streamDeck.pairing;
      if (p?.id === id) {
        db.streamDeck.pairing = null;
        if (allow) db.streamDeck.controllers.push({ id, name: p.name, createdAt: Date.now(), lastSeen: Date.now(), connected: true });
      }
      db.streamDeck.listeners.forEach((f) => f());
      return this.getStreamDeck();
    },
    async removeController(id) {
      db.streamDeck.controllers = db.streamDeck.controllers.filter((c) => c.id !== id);
      return this.getStreamDeck();
    },
    async installStreamDeckPlugin() {
      db.streamDeck.installs++;
    },
    onStreamDeckChanged(cb) {
      db.streamDeck.listeners.push(cb);
      return () => {
        db.streamDeck.listeners = db.streamDeck.listeners.filter((x) => x !== cb);
      };
    },
    async listPlugins() {
      return clone({
        plugins: db.plugins.installed,
        examples: Object.entries(EXAMPLE_PLUGINS).map(([folder, m]) => ({ folder, id: m.id, name: m.name, description: m.description, installed: db.plugins.installed.some((p) => p.manifest.id === m.id) })),
        permissions: PERMISSIONS,
      });
    },
    async inspectPlugin(source) {
      const m = "example" in source ? EXAMPLE_PLUGINS[source.example] : db.plugins.files[source.path];
      if (!m) throw new BackendError({ code: "validation", message: "plugin.json is missing from the package." });
      db.plugins.inspected = clone(m);
      const old = db.plugins.installed.find((p) => p.manifest.id === m.id);
      const requested = { permissions: m.permissions, network: m.network };
      const newPermissions = old ? { permissions: m.permissions.filter((p) => !old.grant.permissions.includes(p)), network: m.network.filter((h) => !old.grant.network.includes(h)) } : requested;
      return clone({ manifest: m, sha256: `sha-${m.id}-${m.version}`, requested, installedVersion: old?.manifest.version ?? null, newPermissions, files: 3 });
    },
    async installPlugin(sha256) {
      const m = db.plugins.inspected;
      if (!m || sha256 !== `sha-${m.id}-${m.version}`) throw new BackendError({ code: "validation", message: "Choose the plugin again; the file changed or the install was already done." });
      db.plugins.inspected = null;
      const settings = Object.fromEntries(m.settings.filter((f) => f.type !== "secret").map((f) => [f.key, f.default ?? (f.type === "toggle" ? false : "")]));
      const old = db.plugins.installed.find((p) => p.manifest.id === m.id);
      const info: import("../lib/types").PluginInfo = { manifest: m, enabled: old?.enabled ?? true, grant: { permissions: m.permissions, network: m.network }, settings: { ...settings, ...(old?.settings ?? {}) }, sha256, installedAt: old?.installedAt ?? Date.now(), updatedAt: Date.now(), status: { state: "running" }, secretsSet: old?.secretsSet ?? [] };
      db.plugins.installed = [...db.plugins.installed.filter((p) => p.manifest.id !== m.id), info];
      (db.plugins.logs[m.id] ??= []).push({ at: Date.now(), level: "info", message: `Installed ${m.name} ${m.version}.` });
      return this.listPlugins();
    },
    async setPluginEnabled(id, enabled) {
      const p = db.plugins.installed.find((x) => x.manifest.id === id)!;
      p.enabled = enabled;
      p.status = enabled ? { state: "running" } : { state: "stopped" };
      return this.listPlugins();
    },
    async restartPlugin(id) {
      (db.plugins.logs[id] ??= []).push({ at: Date.now(), level: "info", message: "Started." });
      return this.listPlugins();
    },
    async uninstallPlugin(id) {
      db.plugins.installed = db.plugins.installed.filter((p) => p.manifest.id !== id);
      return this.listPlugins();
    },
    async savePluginSettings(id, values, secrets) {
      const p = db.plugins.installed.find((x) => x.manifest.id === id)!;
      for (const f of p.manifest.settings) {
        if (f.type === "number" && values[f.key] !== undefined && (Number.isNaN(Number(values[f.key])) || (f.min != null && Number(values[f.key]) < f.min))) {
          throw new BackendError({ code: "validation", message: `${f.label}: must be between ${f.min} and ${f.max}.` });
        }
      }
      p.settings = { ...p.settings, ...values };
      for (const [k, v] of Object.entries(secrets)) {
        if (v) db.plugins.secrets[`${id}/${k}`] = v;
        else delete db.plugins.secrets[`${id}/${k}`];
      }
      p.secretsSet = p.manifest.settings.filter((f) => f.type === "secret" && db.plugins.secrets[`${id}/${f.key}`]).map((f) => f.key);
      return this.listPlugins();
    },
    async pluginLog(id) {
      return clone(db.plugins.logs[id] ?? []);
    },
    async clearPluginLog(id) {
      db.plugins.logs[id] = [];
    },
    async pluginWidget(id, widget) {
      const p = db.plugins.installed.find((x) => x.manifest.id === id)!;
      const w = p.manifest.widgets.find((x) => x.id === widget)!;
      return { name: `${p.manifest.name} · ${w.name}`, html: "<div id=poll></div>", css: "", js: `const ROGUE_PLUGIN = ${JSON.stringify({ plugin: id, widget })};`, width: w.width, height: w.height };
    },
    onPluginLog() {
      return () => {};
    },
    async getVoice() {
      return voiceOverview();
    },
    async setVoiceSettings(settings) {
      if (settings.mode === "wakeWord" && !normalizePhrase(settings.wakeWord)) throw new BackendError({ code: "validation", message: "Enter a wake word." });
      if (settings.mode === "pushToTalk" && !settings.pushToTalk.trim()) throw new BackendError({ code: "validation", message: "Choose a push-to-talk key." });
      db.settings.voice = clone(settings);
      const o = voiceOverview();
      db.voice.statusListeners.forEach((f) => f(o.status));
      return o;
    },
    async listMicrophones() {
      return [
        { id: "mic-usb", name: "USB Microphone", isDefault: true },
        { id: "mic-cam", name: "Webcam Microphone", isDefault: false },
      ];
    },
    async checkVoicePhrases(phrases) {
      if (!db.voice.installed.has(db.settings.voice.language)) return [];
      return phrases.flatMap((p) => {
        const bad = normalizePhrase(p)
          .split(" ")
          .filter((w) => db.voice.unknown.has(w));
        return bad.length ? [`"${p}": The English model doesn't know "${bad.join('", "')}". Try a different word.`] : [];
      });
    },
    async downloadVoiceModel(language) {
      const lang = VOICE_LANGUAGES.find((l) => l.code === language)!;
      db.voice.download = { language, received: lang.sizeBytes, total: lang.sizeBytes, error: "", done: true };
      db.voice.installed.add(language);
      db.voice.statusListeners.forEach((f) => f(voiceOverview().status));
    },
    async cancelVoiceDownload() {},
    async deleteVoiceModel(language) {
      db.voice.installed.delete(language);
      return voiceOverview();
    },
    async clearVoiceLog() {
      db.voice.heard = [];
      return voiceOverview();
    },
    onVoiceStatus(cb) {
      db.voice.statusListeners.push(cb);
      return () => {
        db.voice.statusListeners = db.voice.statusListeners.filter((f) => f !== cb);
      };
    },
    onVoiceHeard(cb) {
      db.voice.heardListeners.push(cb);
      return () => {
        db.voice.heardListeners = db.voice.heardListeners.filter((f) => f !== cb);
      };
    },
    onOverlayChanged(cb) {
      db.automation.overlayListeners.push(cb);
      return () => {
        db.automation.overlayListeners = db.automation.overlayListeners.filter((f) => f !== cb);
      };
    },
    async listOverlays() {
      return db.overlays.list
        .map((o) => ({ id: o.id, name: o.name, width: o.width, height: o.height, widgetCount: o.widgets.length, updatedAt: o.updatedAt }))
        .sort((a, b) => a.name.localeCompare(b.name));
    },
    async getOverlay(id) {
      const o = db.overlays.list.find((x) => x.id === id);
      if (!o) throw new BackendError({ code: "notFound", message: "The overlay was not found." });
      return clone(o);
    },
    async createOverlay(name, width, height, template) {
      if (!name.trim()) throw new BackendError({ code: "validation", message: "Overlay names must be 1–80 characters." });
      if (db.overlays.list.some((o) => o.name.toLowerCase() === name.trim().toLowerCase())) throw new BackendError({ code: "conflict", message: `An overlay named "${name.trim()}" already exists.` });
      const { newWidget } = await import("../features/overlays/widgets");
      const widgets = template === "chatAndAlerts" ? [newWidget("chatBox", { width, height }, []), newWidget("alerts", { width, height }, [])] : template === "startingSoon" ? [newWidget("countdown", { width, height }, [])] : [];
      const o = { id: `ov${++seq}`, name: name.trim(), width, height, widgets, createdAt: Date.now(), updatedAt: Date.now() };
      db.overlays.list.push(o);
      return clone(o);
    },
    async saveOverlay(overlay) {
      const i = db.overlays.list.findIndex((o) => o.id === overlay.id);
      if (i < 0) throw new BackendError({ code: "notFound", message: "The overlay was not found." });
      if (!overlay.name.trim()) throw new BackendError({ code: "validation", message: "Overlay names must be 1–80 characters." });
      for (const w of overlay.widgets) {
        if (w.kind.type === "goal" && w.kind.target <= 0) throw new BackendError({ code: "validation", message: `${w.name}: A goal needs a target above zero and a progress of zero or more.` });
      }
      db.overlays.saves++;
      db.overlays.list[i] = { ...clone(overlay), updatedAt: Date.now() };
      return clone(db.overlays.list[i]);
    },
    async duplicateOverlay(id, name) {
      const src = db.overlays.list.find((o) => o.id === id);
      if (!src) throw new BackendError({ code: "notFound", message: "The overlay was not found." });
      if (db.overlays.list.some((o) => o.name.toLowerCase() === name.trim().toLowerCase())) throw new BackendError({ code: "conflict", message: `An overlay named "${name.trim()}" already exists.` });
      const o = { ...clone(src), id: `ov${++seq}`, name: name.trim(), widgets: src.widgets.map((w) => ({ ...clone(w), id: `w${++seq}` })) };
      db.overlays.list.push(o);
      return clone(o);
    },
    async deleteOverlay(id) {
      const used = db.collections.flatMap((c) => c.scenes.flatMap((sc) => sc.items.filter((it) => it.source.kind === "overlay" && it.source.overlayId === id).map((it) => `${sc.name} › ${it.name}`)));
      if (used.length) throw new BackendError({ code: "conflict", message: `This overlay is used in ${used.join(", ")}. Remove it from those scenes first.` });
      db.overlays.list = db.overlays.list.filter((o) => o.id !== id);
      return this.listOverlays();
    },
    async overlayRuntime() {
      return clone(db.overlays.runtime);
    },
    async overlayTestAlert(overlayId, kind) {
      db.overlays.testAlerts.push([overlayId, kind]);
    },
    async overlayClearAlerts() {
      db.overlays.cleared++;
    },
    async pickFiles() {
      return db.overlays.nextPick ? db.overlays.nextPick.split("|") : [];
    },
    async pickFolder() {
      return db.overlays.nextPick;
    },
    async listScreens() {
      return [{ w: 3440, h: 1440, name: "screen 1" }];
    },
    onFileDrop(cb) {
      db.fileDrop = cb;
      return () => {
        db.fileDrop = null;
      };
    },
    async pickFile() {
      return db.overlays.nextPick;
    },
    async getSystemSnapshot() {
      return { cpuUsagePercent: 12.5, memoryUsedBytes: 8 * 2 ** 30, memoryTotalBytes: 16 * 2 ** 30, appMemoryBytes: 90 * 2 ** 20, appCpuPercent: 0.4, sampledAt: Date.now() };
    },
    async getHardwareInfo() {
      return { osName: "Windows", osVersion: "11", arch: "x86_64", cpuBrand: "Test CPU", physicalCores: 8, logicalCores: 16, totalMemoryBytes: 16 * 2 ** 30 };
    },
    async runSecureStorageSelfTest() {
      return db.selfTestOk
        ? { ok: true, backend: "Windows Credential Manager", detail: "Credentials can be stored, read and removed securely." }
        : { ok: false, backend: "Windows Credential Manager", detail: "Failed while writing a test credential." };
    },
  };

  function botOverview(): import("../lib/types").BotOverview {
    const b = db.bot;
    const names = { twitch: "Twitch", youtube: "YouTube", kick: "Kick", facebook: "Facebook" } as const;
    return clone({
      platforms: (["twitch", "youtube", "kick", "facebook"] as const).map((id) => {
        const p = b.platforms[id];
        return { id, name: names[id], settings: p.settings, signedIn: p.signedIn, hasSecret: !!p.secret, chatState: p.chatState, signIn: p.signIn };
      }),
      commands: [...b.commands].sort((x, y) => x.name.localeCompare(y.name)),
      builtins: ["commands", "points", "addpoints", "removepoints", "permit"], timers: b.timers, moderation: b.moderation, loyalty: b.loyalty,
      giveaway: b.giveaways.find((g) => g.status === "open") ?? null,
    });
  }
  function botLog(kind: import("../lib/types").ChatLogEntry["kind"], user: string | null, text: string, role: import("../lib/types").Role | null = null, platform: import("../lib/types").ChatPlatform | null = null) {
    db.bot.log.push({ seq: db.bot.log.length + 1, at: Date.now(), kind, platform, user, role, text });
  }
  function checkCommand(input: import("../lib/types").BotCommandInput, except?: string) {
    const name = input.name.trim().replace(/^!/, "").toLowerCase();
    if (!/^[\p{L}\p{N}_]{1,30}$/u.test(name)) fail("validation", "Command names are 1-30 letters, digits or _ (the ! is added for you).");
    if (!input.response.trim()) fail("validation", "The response must be 1-500 characters.");
    const clash = db.bot.commands.find((c) => c.id !== except && (c.name === name || c.aliases.includes(name)));
    if (clash) fail("conflict", `!${name} is already used by !${clash.name}.`);
    return name;
  }

  function liveStatus(): import("../lib/types").LiveStatus {
    const destinations = [...db.live.entries()].map(([id, l]) => {
      const d = db.destinations.find((x) => x.id === id)!;
      l.polls++;
      const base = { videoEncoder: "jim_nvenc", totalBytes: l.polls * 500000, totalFrames: l.polls * 60, droppedFrames: 0, connectTimeMs: 120, encoderShared: [...db.live.keys()].some((o) => o !== id && db.destinations.find((x) => x.id === o)?.videoBitrateKbps === d.videoBitrateKbps) };
      const stats: OutputStats = d.serverUrl.includes("down")
        ? { state: "stopped", error: "Could not connect to the server. Check the server URL, your internet connection and firewall.", ...base, totalBytes: 0, bitrateKbps: null, uptimeMs: null }
        : l.polls === 1
          ? { state: "connecting", ...base, bitrateKbps: null, uptimeMs: null }
          : { state: "live", ...base, bitrateKbps: d.videoBitrateKbps * 0.97, uptimeMs: l.polls * 1000, droppedFrames: 3 };
      return { id, name: d.name, platform: d.platform, stats, reconnects: l.reconnects };
    });
    const live = destinations.some((d) => ["connecting", "live", "reconnecting"].includes(d.stats.state));
    return { live, sessionStartedAt: live ? db.liveStartedAt : null, destinations };
  }

  return { backend, db, hearVoice };
}

const PLATFORMS: import("../lib/types").PlatformInfo[] = [
  { id: "twitch", name: "Twitch", servers: [["Automatic (recommended)", "rtmp://live.twitch.tv/app"]], keyHelp: "Twitch Creator Dashboard › Settings › Stream", suggestedMaxKbps: 6000, signIn: "Needs a Twitch developer application (client ID)." },
  { id: "youtube", name: "YouTube Live", servers: [["Primary (RTMPS)", "rtmps://a.rtmps.youtube.com:443/live2"]], keyHelp: "YouTube Studio › Go live", suggestedMaxKbps: null, signIn: "Needs a Google Cloud project." },
  { id: "kick", name: "Kick", servers: [], keyHelp: "Kick Creator Dashboard › Settings › Stream URL & Key", suggestedMaxKbps: null, signIn: "Needs a Kick developer application." },
  { id: "custom", name: "Custom RTMP/RTMPS", servers: [], keyHelp: "From your server or service.", suggestedMaxKbps: null, signIn: "Not applicable." },
];

function validateDestination(input: import("../lib/types").DestinationInput) {
  if (!input.name.trim()) throw new BackendError({ code: "validation", message: "Destination name must be 1-64 characters." });
  if (!/^rtmps?:\/\/[^/\s]+/i.test(input.serverUrl)) throw new BackendError({ code: "validation", message: "Server URL must start with rtmp:// or rtmps://." });
}
