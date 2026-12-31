// Mirrors of the Rust IPC types (serde camelCase). Keep in sync with
// crates/rogue-studio-core and src-tauri/src/commands.rs.

export type UiMode = "beginner" | "professional";

export interface AppSettings {
  uiMode: UiMode;
  activeProfileId: string | null;
  onboardingCompleted: boolean;
  lastSection: string;
  reduceMotion: boolean;
  activeCollectionId: string | null;
  activeSceneId: string | null;
  transition: TransitionSpec;
  voice: VoiceSettings;
  checkUpdates: boolean;
}

export type TransitionKind = "cut" | "fade" | "swipe" | "slide" | "fadeToColor" | "stinger";
export interface TransitionSpec {
  kind: TransitionKind;
  durationMs: number;
  stingerPath: string | null;
  stingerPointMs: number;
}

export type AppSettingsPatch = Partial<Omit<AppSettings, "activeProfileId" | "activeCollectionId" | "activeSceneId" | "voice">>;

export type Fps = "24" | "25" | "29.97" | "30" | "50" | "59.94" | "60";
export type ScaleFilter = "bilinear" | "bicubic" | "lanczos" | "area";
export type ColorFormat = "nv12" | "i420" | "i444" | "p010";
export type ColorSpace = "srgb" | "rec709" | "rec2100Pq" | "rec2100Hlg";
export type ColorRange = "limited" | "full";
export type RecordingContainer = "mkv" | "fragmentedMp4" | "mp4" | "mov";
export type SampleRate = "44100" | "48000";
export type ChannelLayout = "mono" | "stereo";

export interface VideoSettings {
  baseWidth: number;
  baseHeight: number;
  outputWidth: number;
  outputHeight: number;
  fps: Fps;
  scaleFilter: ScaleFilter;
  colorFormat: ColorFormat;
  colorSpace: ColorSpace;
  colorRange: ColorRange;
}

export interface RecordingSettings {
  directory: string | null;
  container: RecordingContainer;
  filenamePattern: string;
  lowDiskWarningGb: number;
  videoBitrateKbps: number;
  /** Bit mask: bit 0 = track 1. */
  audioTracks: number;
  replaySeconds: number;
  replayMaxMb: number;
}

export interface AudioSettings {
  sampleRate: SampleRate;
  channels: ChannelLayout;
}

export interface ProfileSettings {
  video: VideoSettings;
  recording: RecordingSettings;
  audio: AudioSettings;
}

export interface Profile {
  id: string;
  name: string;
  settings: ProfileSettings;
  createdAt: number;
  updatedAt: number;
}

export type ProfileTemplateId = "light" | "standard" | "gaming" | "highQuality";

export interface TemplateInfo {
  id: ProfileTemplateId;
  settings: ProfileSettings;
}

export interface EngineCapabilities {
  cameraCapture: boolean;
  displayCapture: boolean;
  windowCapture: boolean;
  gameCapture: boolean;
  audioInput: boolean;
  audioOutputCapture: boolean;
  applicationAudioCapture: boolean;
  browser: boolean;
  rtmpOutput: boolean;
  recording: boolean;
  replayBuffer: boolean;
  hardwareEncoders: string[];
  videoEncoders: string[];
}

export type EngineState =
  | { state: "notInstalled"; reason: string }
  | { state: "initializing" }
  | { state: "ready" }
  | { state: "failed"; message: string };

export type EngineStatus = {
  engineId: string;
  engineName: string;
  version: string | null;
  license: string | null;
  capabilities: EngineCapabilities;
} & EngineState;

export type DeviceKind = "camera" | "microphone" | "audioOutput" | "display" | "window" | "captureCard";

export interface Device {
  id: string;
  name: string;
  kind: DeviceKind;
  isDefault: boolean;
}

export interface AppPaths {
  dataDir: string;
  database: string;
  logFile: string | null;
  defaultRecordingDir: string | null;
}

export interface AppInfo {
  name: string;
  version: string;
  os: string;
  arch: string;
  schemaVersion: number | null;
  paths: AppPaths;
}

export interface ErrorPayload {
  code: string;
  message: string;
}

export interface Bootstrap {
  app: AppInfo;
  startupError: ErrorPayload | null;
  settings: AppSettings | null;
  profiles: Profile[];
  engine: EngineStatus;
}

export interface ProfilesChanged {
  settings: AppSettings;
  profiles: Profile[];
}

export interface SystemSnapshot {
  cpuUsagePercent: number | null;
  memoryUsedBytes: number;
  memoryTotalBytes: number;
  appMemoryBytes: number | null;
  appCpuPercent: number | null;
  sampledAt: number;
}

export interface HardwareInfo {
  osName: string | null;
  osVersion: string | null;
  arch: string;
  cpuBrand: string | null;
  physicalCores: number | null;
  logicalCores: number;
  totalMemoryBytes: number;
}

export interface SelfTestReport {
  ok: boolean;
  backend: string;
  detail: string;
}

export type OutputState =
  | { state: "idle" }
  | { state: "connecting" }
  | { state: "live" }
  | { state: "reconnecting" }
  | { state: "stopped"; error: string | null };

export type OutputStats = OutputState & {
  videoEncoder: string | null;
  totalBytes: number;
  totalFrames: number;
  droppedFrames: number;
  bitrateKbps: number | null;
  connectTimeMs: number | null;
  uptimeMs: number | null;
  /** The video encoder is shared with another destination (same settings). */
  encoderShared: boolean;
};

// ---------------------------------------------------------------- destinations (M4)

export type Platform = "twitch" | "youtube" | "kick" | "facebook" | "tiktok" | "custom";

export interface PlatformInfo {
  id: Platform;
  name: string;
  /** [label, url] pairs of the platform's published ingest servers. */
  servers: [string, string][];
  keyHelp: string;
  suggestedMaxKbps: number | null;
  signIn: string;
}

export interface DestinationInput {
  name: string;
  platform: Platform;
  serverUrl: string;
  enabled: boolean;
  videoBitrateKbps: number;
  audioBitrateKbps: number;
  keyframeSec: number;
  videoEncoder: string | null;
  reconnectRetries: number;
  reconnectDelaySec: number;
}

/** A saved destination. The stream key never leaves the OS keychain; `hasKey` says whether one is saved. */
export interface Destination extends DestinationInput {
  id: string;
  hasKey: boolean;
}

export interface DestinationLive {
  id: string;
  name: string;
  platform: Platform | string;
  stats: OutputStats;
  reconnects: number;
}

export interface LiveStatus {
  live: boolean;
  sessionStartedAt: number | null;
  destinations: DestinationLive[];
}

export interface GoLiveResult {
  status: LiveStatus;
  /** [destination name, reason] for destinations that could not start. */
  failures: [string, string][];
  engineWarning: string | null;
}

export interface SessionOutput {
  id: string;
  destinationId: string | null;
  name: string;
  platform: string;
  startedAt: number;
  endedAt: number | null;
  bytes: number;
  frames: number;
  droppedFrames: number;
  reconnects: number;
  error: string | null;
}

export interface StreamSession {
  id: string;
  startedAt: number;
  endedAt: number | null;
  outputs: SessionOutput[];
}

export interface StartStreamRequest {
  serverUrl: string;
  streamKey: string;
  videoBitrateKbps: number;
  videoEncoder: string | null;
}

export type SourceSpec =
  | { kind: "colorFill"; rgba: number }
  | { kind: "display"; deviceId: string | null }
  | { kind: "camera"; deviceId: string }
  | { kind: "microphone"; deviceId: string | null }
  | { kind: "desktopAudio"; deviceId: string | null }
  | { kind: "image"; path: string }
  | { kind: "mediaFile"; path: string; looping: boolean }
  | { kind: "overlay"; overlayId: string }
  /** Windows: hooks a game. `window: null` captures any fullscreen game. */
  | { kind: "gameCapture"; window: string | null; captureCursor: boolean }
  | { kind: "windowCapture"; window: string; captureCursor: boolean }
  /** Windows 10 (2004)+: one application's sound. */
  | { kind: "applicationAudio"; window: string }
  | { kind: "browser"; url: string; css: string; width: number; height: number; closeWhenHidden: boolean };

export type SourceKind = SourceSpec["kind"];

export interface Transform {
  fit: boolean;
  x: number;
  y: number;
  scaleX: number;
  scaleY: number;
  rotation: number;
  cropLeft: number;
  cropTop: number;
  cropRight: number;
  cropBottom: number;
}

export type Monitoring = "off" | "monitorOnly" | "monitorAndOutput";

export interface AudioProps {
  volumeDb: number;
  muted: boolean;
  monitoring: Monitoring;
  /** Bit mask of recording tracks 1-6 (bit 0 = track 1 = stream mix). */
  tracks: number;
}

export type FilterSpec =
  | { kind: "noiseSuppression" }
  | { kind: "noiseGate"; openDb: number; closeDb: number }
  | { kind: "compressor"; ratio: number; thresholdDb: number }
  | { kind: "limiter"; thresholdDb: number }
  | { kind: "gain"; db: number }
  | { kind: "equalizer"; lowDb: number; midDb: number; highDb: number }
  | { kind: "chromaKey"; color: number; similarity: number; smoothness: number }
  | { kind: "colorCorrection"; brightness: number; contrast: number; saturation: number; gamma: number; opacity: number };

export type RecordingStats = (
  | { state: "idle" }
  | { state: "recording" }
  | { state: "stopped"; error: string | null }
) & { path: string | null; bytes: number; durationMs: number; droppedFrames: number };

export interface ReplayStatus {
  active: boolean;
  maxSeconds: number;
  saved: string[];
  error: string | null;
}

export interface RecordingEntry {
  id: string;
  kind: "recording" | "replay";
  path: string;
  container: string;
  width: number;
  height: number;
  fps: string;
  startedAt: number;
  endedAt: number | null;
  bytes: number | null;
  error: string | null;
  fileExists: boolean;
}

export interface AudioLevel {
  id: string;
  muted: boolean;
  /** dBFS per channel; null (JSON) or -Infinity means silence. */
  peakDb: (number | null)[];
  magnitudeDb: (number | null)[];
}

export interface SceneItem {
  id: string;
  name: string;
  source: SourceSpec;
  visible: boolean;
  locked: boolean;
  transform: Transform;
  audio: AudioProps;
  filters: FilterSpec[];
  /** Folder in the layer list. Layers in one folder are next to each other. */
  folder: string | null;
}

export interface PlacedLayer {
  id: string;
  folder: string | null;
}

/** The size of a layer's own picture, before crop and scale. */
export interface LayerSize {
  id: string;
  width: number;
  height: number;
}

/** The canvas, and the layers that have a picture now. */
export interface SceneLayout {
  width: number;
  height: number;
  layers: LayerSize[];
  /** Layers whose file isn't on the computer any more. */
  missing: string[];
}

export interface Scene {
  id: string;
  name: string;
  folder: string | null;
  /** Bottom to top. */
  items: SceneItem[];
}

export interface CollectionSummary {
  id: string;
  name: string;
}

export interface Collection extends CollectionSummary {
  scenes: Scene[];
}

export interface ScenesState {
  collections: CollectionSummary[];
  collection: Collection;
  activeSceneId: string;
  /** Sound that plays in every scene and isn't a source of one. */
  mixer: SceneItem[];
  studioSceneId: string | null;
  engineWarning: string | null;
}

export interface ItemPatch {
  name?: string;
  visible?: boolean;
  locked?: boolean;
  transform?: Transform;
  source?: SourceSpec;
  audio?: AudioProps;
  filters?: FilterSpec[];
}

// ---------------------------------------------------------------- bot (M5)

export type Role = "everyone" | "subscriber" | "vip" | "moderator" | "broadcaster";

export interface BotCommand {
  id: string;
  name: string;
  aliases: string[];
  response: string;
  permission: Role;
  globalCooldown: number;
  userCooldown: number;
  /** Cooldowns count separately on each platform. */
  cooldownPerPlatform: boolean;
  enabled: boolean;
  uses: number;
}
export type BotCommandInput = Omit<BotCommand, "id" | "uses">;

export interface BotTimer {
  id: string;
  name: string;
  message: string;
  intervalMinutes: number;
  minLines: number;
  onlyWhenLive: boolean;
  enabled: boolean;
}
export type BotTimerInput = Omit<BotTimer, "id">;

export type ModAction = { kind: "delete" } | { kind: "warn" } | { kind: "timeout"; seconds: number };
export interface FilterRule {
  enabled: boolean;
  action: ModAction;
  exempt: Role;
}
export interface ModerationConfig {
  terms: FilterRule;
  blockedTerms: string[];
  links: FilterRule;
  allowedDomains: string[];
  permitSeconds: number;
  caps: FilterRule;
  capsMinLength: number;
  capsMaxPercent: number;
  warning: string;
}

export interface LoyaltyConfig {
  enabled: boolean;
  pointsName: string;
  command: string;
  pointsPerInterval: number;
  intervalMinutes: number;
  activeMinutes: number;
  onlyWhenLive: boolean;
}

export interface PointsBalance {
  platform: string;
  userId: string;
  login: string;
  displayName: string;
  points: number;
}

export interface GiveawayEntry {
  userId: string;
  login: string;
  displayName: string;
  enteredAt: number;
  winnerRank: number | null;
}
export interface Giveaway {
  id: string;
  title: string;
  keyword: string;
  entryCost: number;
  minRole: Role;
  status: "open" | "closed";
  createdAt: number;
  closedAt: number | null;
  entries: GiveawayEntry[];
}
export interface GiveawayInput {
  title: string;
  keyword: string;
  entryCost: number;
  minRole: Role;
}

export type ChatState =
  | { state: "connecting" }
  | { state: "joined"; readOnly: boolean }
  | { state: "reconnecting"; attempt: number; inSecs: number; reason: string }
  | { state: "stopped"; error: string | null };

export type SignIn =
  | { state: "idle" }
  | { state: "waiting"; userCode: string; verificationUri: string; expiresAt: number }
  | { state: "browser"; url: string }
  | { state: "choosePage"; pages: { id: string; name: string }[] }
  | { state: "done"; login: string }
  | { state: "failed"; error: string };

export type ChatPlatform = "twitch" | "youtube" | "kick" | "facebook";

export interface PlatformSettings {
  clientId: string;
  channel: string;
  login: string | null;
  userId: string | null;
  autoConnect: boolean;
  extra: Record<string, string>;
}

export interface PlatformView {
  id: ChatPlatform;
  name: string;
  settings: PlatformSettings;
  signedIn: boolean;
  /** A client secret / client token is saved in the system keychain. */
  hasSecret: boolean;
  chatState: ChatState;
  signIn: SignIn;
}

export interface BotOverview {
  platforms: PlatformView[];
  commands: BotCommand[];
  builtins: string[];
  timers: BotTimer[];
  moderation: ModerationConfig;
  loyalty: LoyaltyConfig;
  giveaway: Giveaway | null;
}

export interface ChatLogEntry {
  seq: number;
  at: number;
  kind: "chat" | "bot" | "mod" | "event" | "notice" | "error" | "test";
  platform: ChatPlatform | null;
  user: string | null;
  role: Role | null;
  text: string;
}
export interface StreamCategory {
  id: string;
  name: string;
}
/** Title and category on one platform. */
export interface StreamInfo {
  platform: ChatPlatform;
  name: string;
  title: string;
  category: StreamCategory | null;
  hasCategories: boolean;
  /** Why it can't be changed now. */
  problem: string | null;
}
export interface ChatLog {
  entries: ChatLogEntry[];
  states: Record<ChatPlatform, ChatState>;
  signIn: Record<ChatPlatform, SignIn>;
}

// ----------------------------------------------------------------- overlays

/** 0xRRGGBBAA. */
export type Rgba = number;
export type TextAlign = "left" | "center" | "right";

export interface TextStyle {
  /** Font family; "" is the built-in font (Inter). */
  font: string;
  size: number;
  color: Rgba;
  bold: boolean;
  italic: boolean;
  align: TextAlign;
  shadow: boolean;
  /** Alpha 0 = no outline. */
  outline: Rgba;
}

export type ImageFit = "contain" | "cover" | "stretch";
export type ActivityKind = "follow" | "subscribe" | "giftSubs" | "cheer" | "raid" | "superChat" | "membership" | "giveawayWinner" | "firstChat" | "tip" | "charityDonation" | "crowdControl";

export type WidgetKind =
  | { type: "text"; text: string; style: TextStyle; background: Rgba; padding: number }
  | { type: "image"; path: string; fit: ImageFit }
  | { type: "shape"; fill: Rgba; radius: number; borderColor: Rgba; borderWidth: number }
  | { type: "chatBox"; style: TextStyle; maxLines: number; hideAfterSecs: number; showPlatform: boolean; hideCommands: boolean; background: Rgba; padding: number }
  | { type: "alerts"; style: TextStyle; background: Rgba; durationSecs: number; kinds: ActivityKind[]; templates: Partial<Record<ActivityKind, string>>; imagePath: string }
  | { type: "recentEvents"; style: TextStyle; background: Rgba; maxItems: number; kinds: ActivityKind[] }
  | { type: "goal"; title: string; current: number; target: number; style: TextStyle; barColor: Rgba; trackColor: Rgba }
  | { type: "countdown"; targetMs: number; label: string; doneText: string; style: TextStyle; background: Rgba }
  | { type: "leaderboard"; title: string; count: number; style: TextStyle; background: Rgba }
  | { type: "nowPlaying"; filePath: string; prefix: string; style: TextStyle; background: Rgba }
  | { type: "viewerCount"; label: string; platform: string; style: TextStyle; background: Rgba }
  | { type: "heartRate"; label: string; showUnit: boolean; beat: boolean; heartColor: Rgba; highBpm: number; highColor: Rgba; style: TextStyle; background: Rgba }
  | { type: "custom"; html: string; css: string; js: string };

export type WidgetType = WidgetKind["type"];

export interface Widget {
  id: string;
  name: string;
  x: number;
  y: number;
  width: number;
  height: number;
  opacity: number;
  visible: boolean;
  locked: boolean;
  kind: WidgetKind;
}

export interface Overlay {
  id: string;
  name: string;
  width: number;
  height: number;
  widgets: Widget[];
  createdAt: number;
  updatedAt: number;
}

export interface OverlaySummary {
  id: string;
  name: string;
  width: number;
  height: number;
  widgetCount: number;
  updatedAt: number;
}

export type OverlayTemplate = "blank" | "chatAndAlerts" | "startingSoon";

export interface OverlayRuntime {
  /** Local browser-source server; null while starting or if no port was free. */
  server: { port: number; base: string; keyQuery: string } | null;
  serverError: string | null;
  fonts: string[];
  canvas: [number, number];
}

// --------------------------------------------------------------- automation

export type Trigger =
  | { type: "chatCommand"; command: string; minRole: Role }
  | { type: "chatKeyword"; text: string; minRole: Role }
  | { type: "activity"; kind: ActivityKind; minAmount: number; contains?: string }
  | { type: "streamStarted" }
  | { type: "streamStopped" }
  | { type: "recordingStarted" }
  | { type: "recordingStopped" }
  | { type: "sceneChanged"; sceneId: string | null }
  | { type: "hotkey"; accelerator: string }
  | { type: "webhook" }
  | { type: "interval"; minutes: number; onlyWhenLive: boolean }
  | { type: "voiceCommand"; phrases: string[] }
  | { type: "pluginEvent"; pluginId: string; event: string }
  | { type: "heartRate"; above: boolean; bpm: number }
  | { type: "streamerBot"; custom: boolean; name: string };
export type TriggerType = Trigger["type"];

export type Compare = "eq" | "ne" | "gt" | "ge" | "lt" | "le" | "contains";
export type Condition =
  | { type: "live"; live: boolean }
  | { type: "scene"; sceneId: string; is: boolean }
  | { type: "variable"; name: string; op: Compare; value: string }
  | { type: "timeBetween"; from: string; to: string }
  | { type: "platform"; platform: string }
  | { type: "heartRate"; op: Compare; bpm: number };
export type ConditionType = Condition["type"];

export type ToggleOp = "on" | "off" | "toggle";
export type SetOp = "set" | "add";
export type SoundOutput = "auto" | "stream" | "speakers";
export type Action =
  | { type: "switchScene"; sceneId: string }
  | { type: "sourceVisibility"; sceneId: string; itemId: string; visible: ToggleOp }
  | { type: "sourceMute"; sceneId: string; itemId: string; muted: ToggleOp }
  | { type: "widgetVisibility"; overlayId: string; widgetId: string; visible: ToggleOp }
  | { type: "adjustGoal"; overlayId: string; widgetId: string; op: SetOp; amount: string }
  | { type: "sendChat"; text: string; platform: string | null }
  | { type: "wait"; seconds: number }
  | { type: "startRecording" }
  | { type: "stopRecording" }
  | { type: "saveReplay" }
  | { type: "startStream" }
  | { type: "stopStream" }
  | { type: "setVariable"; name: string; op: SetOp; value: string }
  | { type: "pluginAction"; pluginId: string; action: string; params: Record<string, unknown> }
  | { type: "playSound"; path: string; volume: number; output: SoundOutput }
  | { type: "showAlert"; overlayId: string; widgetId: string; text: string }
  | { type: "streamerBotAction"; actionId: string; name: string; args: Record<string, string> }
  | { type: "vtubeHotkey"; hotkeyId: string; name: string }
  | { type: "vtubeExpression"; file: string; active: ToggleOp }
  | { type: "vtubeModel"; modelId: string; name: string }
  | { type: "discordMessage"; text: string; mentions: boolean };
export type ActionType = Action["type"];

export interface WorkflowInput {
  name: string;
  enabled: boolean;
  trigger: Trigger;
  conditions: Condition[];
  actions: Action[];
  cooldownSecs: number;
}

export interface Workflow extends WorkflowInput {
  id: string;
  createdAt: number;
  updatedAt: number;
}

export type RunOutcome = { kind: "running" } | { kind: "done" } | { kind: "failed"; error: string } | { kind: "skipped"; reason: string };

export interface RunRecord {
  seq: number;
  at: number;
  workflowId: string;
  workflowName: string;
  trigger: string;
  outcome: RunOutcome;
  steps: { action: string; ok: boolean; detail: string }[];
}

export interface AutomationOverview {
  workflows: Workflow[];
  /** Newest first. */
  runs: RunRecord[];
  vars: [string, string][];
  unavailableHotkeys: string[];
  running: string[];
}

export interface WebhookInfo {
  url: string | null;
  secret: string;
}

// ------------------------------------------------------------------ voice

export type ListenMode = "wakeWord" | "pushToTalk" | "always";

export interface VoiceSettings {
  enabled: boolean;
  language: string;
  mode: ListenMode;
  wakeWord: string;
  pushToTalk: string;
  device: string | null;
  minConfidence: number;
}

export type Listening = "off" | "noLibrary" | "noModel" | "noPhrases" | "starting" | "listening" | "error";

export interface VoiceStatus {
  state: Listening;
  message: string;
  microphone: string;
  phrases: number;
  talking: boolean;
}

export interface HeardEntry {
  atMs: number;
  text: string;
  ran: string[];
  note: string;
}

export interface VoiceLanguage {
  code: string;
  name: string;
  model: string;
  url: string;
  sizeBytes: number;
  sha256: string;
  defaultWakeWord: string;
  installed: boolean;
}

export interface VoiceDownload {
  language: string;
  received: number;
  total: number;
  error: string;
  done: boolean;
}

export interface PhraseProblem {
  workflowId: string;
  phrase: string;
  message: string;
}

export interface VoiceOverview {
  settings: VoiceSettings;
  status: VoiceStatus;
  heard: HeardEntry[];
  problems: PhraseProblem[];
  languages: VoiceLanguage[];
  download: VoiceDownload | null;
  level: number;
  libraryAvailable: boolean;
}

export interface Microphone {
  id: string;
  name: string;
  isDefault: boolean;
}

// ------------------------------------------------------------------ plugins

export type PluginFieldKind = "text" | "number" | "toggle" | "select" | "secret";

export interface PluginField {
  key: string;
  label: string;
  type: PluginFieldKind;
  default?: unknown;
  help: string;
  options: { value: string; label: string }[];
  min?: number | null;
  max?: number | null;
  maxLength?: number | null;
}

export interface PluginManifest {
  id: string;
  name: string;
  version: string;
  author: string;
  description: string;
  homepage?: string | null;
  main: string;
  apiVersion: number;
  permissions: string[];
  network: string[];
  settings: PluginField[];
  actions: { id: string; label: string; description: string; params: PluginField[] }[];
  triggers: { id: string; label: string; description: string; fields: string[] }[];
  widgets: { id: string; name: string; html: string; css?: string | null; js?: string | null; width: number; height: number }[];
}

export interface PluginGrant {
  permissions: string[];
  network: string[];
}

export type PluginStatus = { state: "starting" } | { state: "running" } | { state: "stopped" } | { state: "failed"; message: string };

export interface PluginInfo {
  manifest: PluginManifest;
  enabled: boolean;
  grant: PluginGrant;
  settings: Record<string, unknown>;
  sha256: string;
  installedAt: number;
  updatedAt: number;
  status: PluginStatus;
  secretsSet: string[];
}

export interface PluginsOverview {
  plugins: PluginInfo[];
  examples: { folder: string; id: string; name: string; description: string; installed: boolean }[];
  permissions: { key: string; description: string; risk: "low" | "medium" | "high" }[];
}

export interface PluginInspection {
  manifest: PluginManifest;
  sha256: string;
  requested: PluginGrant;
  installedVersion: string | null;
  newPermissions: PluginGrant;
  files: number;
}

export interface PluginLogLine {
  at: number;
  level: "debug" | "info" | "warn" | "error";
  message: string;
}

export interface PluginWidgetCode {
  name: string;
  html: string;
  css: string;
  js: string;
  width: number;
  height: number;
}

// ------------------------------------------------------------------ release

export interface UpdateAvailable {
  version: string;
  notes: string;
  date: string | null;
}

export interface UpdateStatus {
  configured: boolean;
  currentVersion: string;
  checkAutomatically: boolean;
  lastChecked: number | null;
  available: UpdateAvailable | null;
  installing: boolean;
}

/** What's in a backup, shown before anything is put back. */
export interface BackupSummary {
  createdAt: number;
  app: string;
  collections: number;
  scenes: number;
  profiles: number;
  destinations: number;
  overlays: number;
  workflows: number;
  commands: number;
  /** Holds loyalty points and automation variables. */
  viewers: boolean;
  /** Plugins it has settings for that aren't installed here. */
  missingPlugins: string[];
}

export interface BackupOverview {
  /** Whether this build can keep backups online. */
  online: boolean;
  /** Who is signed in with Rogue ID. */
  person: { sub: string; name: string } | null;
}

export interface OnlineBackup {
  id: string;
  createdAt: number;
  bytes: number;
  app: string;
}

export interface CrashSummary {
  id: string;
  atMs: number;
  kind: "panic" | "unclean";
  summary: string;
}

export interface CrashOverview {
  reports: CrashSummary[];
  notice: CrashSummary | null;
  folder: string;
  canReport: boolean;
}

export interface AboutInfo {
  version: string;
  licence: string;
  sourceUrl: string | null;
  os: string;
  arch: string;
  dataFolder: string;
}

// ------------------------------------------------------------- integrations

export type IntegrationId = "pulsoid" | "hypeRate" | "crowdControl" | "streamlabs" | "streamElements" | "tiltify" | "donorDrive" | "streamerBot" | "vtubeStudio" | "discord";

export interface IntegrationField {
  key: string;
  label: string;
  help: string;
  kind: "text" | "secret" | "port" | "select";
  required: boolean;
  default: string;
  options: [string, string][];
}

export type IntegrationStatus =
  | { state: "off" }
  | { state: "connecting" }
  | { state: "connected"; detail: string }
  | { state: "retrying"; reason: string; inSecs: number }
  | { state: "failed"; error: string };

export type IntegrationSignIn = { state: "waiting"; url: string; code: string } | { state: "failed"; error: string };

export interface IntegrationInfo {
  service: IntegrationId;
  name: string;
  enabled: boolean;
  status: IntegrationStatus;
  fields: IntegrationField[];
  options: Record<string, string>;
  /** Secrets saved in the keychain (never their values). */
  secretsSet: string[];
  hasSignIn: boolean;
  signIn: IntegrationSignIn | null;
}

export interface IntegrationEvent {
  kind: ActivityKind;
  platform: string;
  user: string;
  amount: string;
  message: string;
  atMs: number;
}

export interface IntegrationsOverview {
  services: IntegrationInfo[];
  heartRate: number | null;
  charity: { service: IntegrationId; raised: string; goal: string | null } | null;
  recent: IntegrationEvent[];
}

/** What a connected app offers to choose from. */
export interface IntegrationCatalog {
  actions?: { id: string; name: string; group?: string; enabled?: boolean }[];
  model?: string;
  hotkeys?: { id: string; name: string; type: string }[];
  expressions?: { file: string; name: string; active: boolean }[];
  models?: { id: string; name: string }[];
}

export interface StreamDeckOverview {
  controllers: { id: string; name: string; createdAt: number; lastSeen: number; connected: boolean }[];
  pairing: { id: string; name: string; code: string } | null;
  supported: boolean;
}

/** Something of somebody's own with a date, in another Rogue product. */
export interface ComingUpItem {
  id: string;
  /** "Rogue Events" */
  name: string;
  title: string;
  /** "You host it" */
  why: string;
  at: number;
  /** Only a day, without a time. */
  day: boolean;
}

export interface ComingUp {
  /** Whether they switched it on for Rogue Studio, at Rogue ID. */
  on: boolean;
  items: ComingUpItem[];
}
