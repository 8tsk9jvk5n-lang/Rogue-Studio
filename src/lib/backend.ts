// The frontend's only door to the Rust side. Components never call
// `invoke` directly; they receive a `Backend` through context, which lets
// tests substitute an in-memory implementation without mocking modules.

import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { availableMonitors } from "@tauri-apps/api/window";
import { even, type Size } from "./resolutions";
import type {
  PlacedLayer,
  SceneItem,
  SceneLayout,
  AboutInfo,
  BackupOverview,
  BackupSummary,
  ComingUp,
  OnlineBackup,
  BotCommandInput,
  CrashOverview,
  HeardEntry,
  UpdateAvailable,
  UpdateStatus,
  PluginInspection,
  PluginLogLine,
  PluginsOverview,
  PluginWidgetCode,
  Microphone,
  VoiceOverview,
  VoiceSettings,
  VoiceStatus,
  BotOverview,
  BotTimerInput,
  ChatLog,
  ChatPlatform,
  ActivityKind,
  AutomationOverview,
  WebhookInfo,
  WorkflowInput,
  IntegrationCatalog,
  IntegrationId,
  IntegrationSignIn,
  IntegrationsOverview,
  StreamDeckOverview,
  Overlay,
  OverlayRuntime,
  OverlaySummary,
  OverlayTemplate,
  Giveaway,
  GiveawayInput,
  LoyaltyConfig,
  ModerationConfig,
  PointsBalance,
  Role,
  SignIn,
  AudioLevel,
  AppSettings,
  AppSettingsPatch,
  Bootstrap,
  Destination,
  DestinationInput,
  Device,
  DeviceKind,
  GoLiveResult,
  LiveStatus,
  PlatformInfo,
  StreamCategory,
  StreamInfo,
  StreamSession,
  EngineStatus,
  ErrorPayload,
  HardwareInfo,
  ItemPatch,
  OutputStats,
  RecordingEntry,
  RecordingStats,
  ReplayStatus,
  ScenesState,
  SourceSpec,
  Profile,
  ProfileSettings,
  ProfileTemplateId,
  ProfilesChanged,
  SelfTestReport,
  StartStreamRequest,
  SystemSnapshot,
  TemplateInfo,
} from "./types";

export const IMAGE_FILES = ["png", "jpg", "jpeg", "gif", "webp", "bmp"];
export const SOUND_FILES = ["mp3", "wav", "ogg", "flac", "m4a", "aac", "opus"];
export const VIDEO_FILES = ["mp4", "mov", "webm", "mkv", "avi", "m4v", "flv", "ts"];

export interface Backend {
  getBootstrap(): Promise<Bootstrap>;
  updateAppSettings(patch: AppSettingsPatch): Promise<AppSettings>;
  listProfiles(): Promise<Profile[]>;
  createProfile(name: string, template: ProfileTemplateId): Promise<Profile>;
  renameProfile(id: string, name: string): Promise<Profile>;
  duplicateProfile(id: string, name: string): Promise<Profile>;
  deleteProfile(id: string): Promise<ProfilesChanged>;
  setActiveProfile(id: string): Promise<AppSettings>;
  updateProfileSettings(id: string, settings: ProfileSettings): Promise<Profile>;
  listProfileTemplates(): Promise<TemplateInfo[]>;
  getEngineStatus(): Promise<EngineStatus>;
  listDevices(kind: DeviceKind): Promise<Device[]>;
  getSystemSnapshot(): Promise<SystemSnapshot>;
  getHardwareInfo(): Promise<HardwareInfo>;
  runSecureStorageSelfTest(): Promise<SelfTestReport>;
  startStream(request: StartStreamRequest): Promise<void>;
  stopStream(): Promise<void>;
  getStreamStats(): Promise<OutputStats>;
  setPreview(enabled: boolean): Promise<void>;
  getAudioLevels(): Promise<AudioLevel[]>;
  setStudioMode(enabled: boolean): Promise<ScenesState>;
  setStudioScene(id: string): Promise<ScenesState>;
  studioTransition(): Promise<ScenesState>;
  studioPreviewUrl(nonce: number): string | null;
  startRecording(): Promise<{ path: string; warning: string | null }>;
  stopRecording(): Promise<void>;
  getRecordingStatus(): Promise<RecordingStats>;
  listRecordings(): Promise<RecordingEntry[]>;
  removeRecording(id: string): Promise<RecordingEntry[]>;
  /** Plays it in the computer's own player, or shows it in its folder. */
  openRecording(id: string, inFolder: boolean): Promise<void>;
  startReplayBuffer(): Promise<ReplayStatus>;
  stopReplayBuffer(): Promise<void>;
  saveReplay(): Promise<void>;
  getReplayStatus(): Promise<ReplayStatus>;
  /** URL of the latest preview frame, or null when previews cannot be shown. */
  /** `nonce` ≤ 0: a new viewer; above: waits until the picture changed. */
  previewUrl(nonce: number): string | null;
  getScenes(): Promise<ScenesState>;
  createScene(name?: string): Promise<ScenesState>;
  renameScene(id: string, name: string): Promise<ScenesState>;
  duplicateScene(id: string, name: string): Promise<ScenesState>;
  deleteScene(id: string): Promise<ScenesState>;
  reorderScenes(ids: string[]): Promise<ScenesState>;
  setActiveScene(id: string): Promise<ScenesState>;
  addSceneItem(sceneId: string, source: SourceSpec, name?: string): Promise<ScenesState>;
  /** Also changes a channel of the mixer. */
  updateSceneItem(id: string, patch: ItemPatch): Promise<ScenesState>;
  addMixerChannels(channels: { source: SourceSpec; name: string }[]): Promise<ScenesState>;
  removeSceneItem(id: string): Promise<ScenesState>;
  reorderSceneItems(sceneId: string, ids: string[]): Promise<ScenesState>;
  /** Order (bottom to top) and folders of a scene's layers. */
  arrangeSceneItems(sceneId: string, placed: PlacedLayer[]): Promise<ScenesState>;
  /** Shows, hides, locks or unlocks every layer in a folder. */
  updateLayerFolder(sceneId: string, folder: string, patch: { visible?: boolean; locked?: boolean }): Promise<ScenesState>;
  /** Undo and redo: the scene's sources as they were, bottom to top. */
  restoreSceneItems(sceneId: string, items: SceneItem[]): Promise<ScenesState>;
  getSceneLayout(sceneId: string): Promise<SceneLayout>;
  /** Changed video or sound settings that are used once nothing is being sent or recorded. */
  profileWaits(): Promise<boolean>;
  createCollection(name: string): Promise<ScenesState>;
  renameCollection(id: string, name: string): Promise<ScenesState>;
  deleteCollection(id: string): Promise<ScenesState>;
  setActiveCollection(id: string): Promise<ScenesState>;
  setSceneFolder(id: string, folder: string | null): Promise<ScenesState>;
  /** Asks where to save, then writes the file. Resolves false if cancelled. */
  /** Like pickFile, but more than one may be chosen. */
  pickFiles(kind: "image" | "media"): Promise<string[]>;
  /** Asks for a folder. Resolves null if cancelled. */
  pickFolder(): Promise<string | null>;
  /** The size of every screen, in real pixels. */
  listScreens(): Promise<Size[]>;
  /** Files dragged from the computer onto the window. Returns an unsubscribe function. */
  onFileDrop(cb: (e: { type: "over" | "leave" } | { type: "drop"; paths: string[] }) => void): () => void;
  exportCollection(id: string, suggestedName: string): Promise<boolean>;
  /** Asks for a file and imports it. Resolves null if cancelled. */
  importCollection(): Promise<ScenesState | null>;
  listPlatforms(): Promise<PlatformInfo[]>;
  listDestinations(): Promise<Destination[]>;
  /** The key goes straight to the OS keychain; it is never returned. */
  createDestination(input: DestinationInput, streamKey: string): Promise<Destination[]>;
  /** `streamKey` replaces the saved key when given. */
  updateDestination(id: string, input: DestinationInput, streamKey: string | null): Promise<Destination[]>;
  setDestinationEnabled(id: string, enabled: boolean): Promise<Destination[]>;
  deleteDestination(id: string): Promise<Destination[]>;
  /** Starts the given destinations, or every enabled one. */
  goLive(ids?: string[]): Promise<GoLiveResult>;
  /** Stops the given destinations, or all. */
  endLive(ids?: string[]): Promise<LiveStatus>;
  getLiveStatus(): Promise<LiveStatus>;
  listStreamSessions(): Promise<StreamSession[]>;
  deleteStreamSession(id: string): Promise<StreamSession[]>;
  getBot(): Promise<BotOverview>;
  botConnect(platform: ChatPlatform, channel?: string): Promise<BotOverview>;
  botDisconnect(platform: ChatPlatform): Promise<BotOverview>;
  getChatLog(after: number): Promise<ChatLog>;
  /** To one platform, or every chat that can send when `platform` is omitted. */
  botSay(text: string, platform?: ChatPlatform): Promise<void>;
  /** Every signed-in platform whose title can be changed. */
  getStreamInfo(): Promise<StreamInfo[]>;
  searchStreamCategories(platform: ChatPlatform, query: string): Promise<StreamCategory[]>;
  /** null leaves it as it is. */
  setStreamInfo(platform: ChatPlatform, title: string | null, categoryId: string | null): Promise<void>;
  /** Runs text through the bot as a pretend viewer; nothing reaches Twitch. */
  botTestMessage(text: string, role: Role): Promise<void>;
  /** The secret (client secret / client token) goes to the system keychain and is never returned. */
  botSetCredentials(platform: ChatPlatform, clientId: string, secret: string | null): Promise<BotOverview>;
  botSetOption(platform: ChatPlatform, key: string, value: string): Promise<BotOverview>;
  botStartSignIn(platform: ChatPlatform): Promise<SignIn>;
  botCancelSignIn(platform: ChatPlatform): Promise<void>;
  botSignOut(platform: ChatPlatform): Promise<BotOverview>;
  facebookChoosePage(pageId: string): Promise<BotOverview>;
  createBotCommand(input: BotCommandInput): Promise<BotOverview>;
  updateBotCommand(id: string, input: BotCommandInput): Promise<BotOverview>;
  deleteBotCommand(id: string): Promise<BotOverview>;
  createBotTimer(input: BotTimerInput): Promise<BotOverview>;
  updateBotTimer(id: string, input: BotTimerInput): Promise<BotOverview>;
  deleteBotTimer(id: string): Promise<BotOverview>;
  setBotModeration(config: ModerationConfig): Promise<BotOverview>;
  setBotLoyalty(config: LoyaltyConfig): Promise<BotOverview>;
  listBotPoints(search: string | null): Promise<PointsBalance[]>;
  setBotPoints(platform: string, userId: string, points: number, search: string | null): Promise<PointsBalance[]>;
  resetBotPoints(): Promise<PointsBalance[]>;
  startGiveaway(input: GiveawayInput): Promise<BotOverview>;
  closeGiveaway(id: string): Promise<Giveaway[]>;
  drawGiveaway(id: string): Promise<Giveaway[]>;
  listGiveaways(): Promise<Giveaway[]>;
  deleteGiveaway(id: string): Promise<Giveaway[]>;
  /** Opens a platform's sign-in or developer page in the system browser (only those pages are allowed). */
  openExternal(url: string): Promise<void>;
  listOverlays(): Promise<OverlaySummary[]>;
  getOverlay(id: string): Promise<Overlay>;
  createOverlay(name: string, width: number, height: number, template: OverlayTemplate): Promise<Overlay>;
  saveOverlay(overlay: Overlay): Promise<Overlay>;
  duplicateOverlay(id: string, name: string): Promise<Overlay>;
  deleteOverlay(id: string): Promise<OverlaySummary[]>;
  overlayRuntime(): Promise<OverlayRuntime>;
  overlayTestAlert(overlayId: string | null, kind: ActivityKind): Promise<void>;
  overlayClearAlerts(): Promise<void>;
  getAutomation(): Promise<AutomationOverview>;
  createWorkflow(input: WorkflowInput): Promise<AutomationOverview>;
  updateWorkflow(id: string, input: WorkflowInput): Promise<AutomationOverview>;
  setWorkflowEnabled(id: string, enabled: boolean): Promise<AutomationOverview>;
  deleteWorkflow(id: string): Promise<AutomationOverview>;
  runWorkflow(id: string): Promise<AutomationOverview>;
  setAutomationVar(name: string, value: string): Promise<AutomationOverview>;
  deleteAutomationVar(name: string): Promise<AutomationOverview>;
  clearAutomationRuns(): Promise<AutomationOverview>;
  workflowWebhook(id: string, regenerate: boolean): Promise<WebhookInfo>;
  /** Fires when scenes change outside the UI (automation). Returns an unsubscribe function. */
  onScenesChanged(cb: () => void): () => void;
  /** Fires with an overlay id when automation changed it. */
  onOverlayChanged(cb: (id: string) => void): () => void;
  getVoice(): Promise<VoiceOverview>;
  setVoiceSettings(settings: VoiceSettings): Promise<VoiceOverview>;
  listMicrophones(): Promise<Microphone[]>;
  /** Problems with phrases for the current language (unknown words…). */
  checkVoicePhrases(phrases: string[]): Promise<string[]>;
  downloadVoiceModel(language: string): Promise<void>;
  cancelVoiceDownload(): Promise<void>;
  deleteVoiceModel(language: string): Promise<VoiceOverview>;
  clearVoiceLog(): Promise<VoiceOverview>;
  onVoiceStatus(cb: (status: VoiceStatus) => void): () => void;
  onVoiceHeard(cb: (entry: HeardEntry) => void): () => void;
  /** Native file picker; null when cancelled. */
  pickFile(kind: "image" | "media" | "text" | "plugin" | "sound"): Promise<string | null>;
  updateStatus(): Promise<UpdateStatus>;
  checkForUpdates(): Promise<UpdateStatus>;
  /** Downloads, verifies, installs and restarts the app (does not return on success). */
  installUpdate(): Promise<void>;
  onUpdateAvailable(cb: (u: UpdateAvailable) => void): () => void;
  onUpdateProgress(cb: (p: { received: number; total: number | null }) => void): () => void;
  backupOverview(): Promise<BackupOverview>;
  /** Asks where to save, then writes the file. Resolves false if cancelled. */
  saveBackupFile(viewers: boolean): Promise<boolean>;
  /** Asks for a file and reads it. Changes nothing. Resolves null if cancelled. */
  lookAtBackupFile(): Promise<{ path: string; summary: BackupSummary } | null>;
  /** Puts it back and restarts the app (does not return on success). */
  restoreBackupFile(path: string): Promise<void>;
  /** Opens the browser and waits until the person is back. */
  onlineSignIn(): Promise<BackupOverview>;
  onlineCancelSignIn(): Promise<void>;
  onlineSignOut(): Promise<BackupOverview>;
  onlineBackups(): Promise<OnlineBackup[]>;
  saveBackupOnline(): Promise<OnlineBackup[]>;
  lookAtOnlineBackup(id: string): Promise<BackupSummary>;
  /** Puts it back and restarts the app (does not return on success). */
  restoreOnlineBackup(id: string): Promise<void>;
  /** One of them, or all when id is null. */
  deleteOnlineBackup(id: string | null): Promise<OnlineBackup[]>;
  /** Somebody's own next events and work in the other Rogue products, when they switched that on. */
  comingUp(): Promise<ComingUp>;
  /** Opens one of them in the browser. */
  openComingUp(id: string): Promise<void>;
  crashReports(): Promise<CrashOverview>;
  readCrashReport(id: string): Promise<string>;
  /** Deletes one report, or all when id is null. */
  deleteCrashReport(id: string | null): Promise<CrashOverview>;
  dismissCrashNotice(): Promise<void>;
  openCrashFolder(): Promise<void>;
  /** Opens a pre-filled issue in the browser for the user to review (builds with an issues address). */
  reportCrash(id: string): Promise<void>;
  about(): Promise<AboutInfo>;
  openDownloadPage(): Promise<void>;
  legalText(which: "licence" | "notices"): Promise<string>;
  getIntegrations(): Promise<IntegrationsOverview>;
  /** Saves options and secrets (`null` deletes a secret), then reconnects. */
  saveIntegration(service: IntegrationId, options: Record<string, string>, secrets: Record<string, string | null>): Promise<IntegrationsOverview>;
  setIntegrationEnabled(service: IntegrationId, enabled: boolean): Promise<IntegrationsOverview>;
  /** Starts signing in; open the returned address. It finishes in the background. */
  integrationSignIn(service: IntegrationId): Promise<IntegrationSignIn>;
  integrationCancelSignIn(service: IntegrationId): Promise<IntegrationsOverview>;
  integrationSignOut(service: IntegrationId): Promise<IntegrationsOverview>;
  /** A sample through alerts, widgets and workflows (Discord: a real message). */
  integrationTest(service: IntegrationId): Promise<void>;
  integrationCatalog(service: IntegrationId): Promise<IntegrationCatalog>;
  onIntegrationsChanged(cb: () => void): () => void;
  getStreamDeck(): Promise<StreamDeckOverview>;
  answerPairing(id: string, allow: boolean): Promise<StreamDeckOverview>;
  removeController(id: string): Promise<StreamDeckOverview>;
  installStreamDeckPlugin(): Promise<void>;
  onStreamDeckChanged(cb: () => void): () => void;
  listPlugins(): Promise<PluginsOverview>;
  /** Reads a package (a chosen file or a bundled example) without installing it. */
  inspectPlugin(source: { path: string } | { example: string }): Promise<PluginInspection>;
  /** Installs the package last inspected; `sha256` must match what was shown. */
  installPlugin(sha256: string): Promise<PluginsOverview>;
  setPluginEnabled(id: string, enabled: boolean): Promise<PluginsOverview>;
  restartPlugin(id: string): Promise<PluginsOverview>;
  uninstallPlugin(id: string): Promise<PluginsOverview>;
  /** `secrets`: new value, or null to clear; keys left out are unchanged. */
  savePluginSettings(id: string, values: Record<string, unknown>, secrets: Record<string, string | null>): Promise<PluginsOverview>;
  pluginLog(id: string): Promise<PluginLogLine[]>;
  clearPluginLog(id: string): Promise<void>;
  pluginWidget(id: string, widget: string): Promise<PluginWidgetCode>;
  onPluginLog(cb: (e: { plugin: string; line: PluginLogLine }) => void): () => void;
  /** Called when the media engine changes state (e.g. finishes starting). Returns an unsubscribe function. */
  onEngineStatus(cb: (status: EngineStatus) => void): () => void;
}

/** Error raised for any failed backend call. `code` matches CoreError::code. */
export class BackendError extends Error {
  readonly code: string;
  constructor(payload: ErrorPayload) {
    super(payload.message);
    this.name = "BackendError";
    this.code = payload.code;
  }
}

export const NOT_IN_DESKTOP: ErrorPayload = {
  code: "no_desktop_runtime",
  message:
    "Rogue Studio is running in a plain browser, so its desktop backend is not available. Start it with `npm run tauri dev`.",
};

export function toBackendError(e: unknown): BackendError {
  if (e instanceof BackendError) return e;
  if (e && typeof e === "object" && "code" in e && "message" in e) {
    return new BackendError(e as ErrorPayload);
  }
  return new BackendError({ code: "unknown", message: e instanceof Error ? e.message : String(e) });
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) throw new BackendError(NOT_IN_DESKTOP);
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw toBackendError(e);
  }
}

function subscribe<T>(event: string, cb: (payload: T) => void): () => void {
  if (!isTauri()) return () => {};
  let unlisten: (() => void) | null = null;
  let cancelled = false;
  listen<T>(event, (e) => cb(e.payload)).then((u) => {
    if (cancelled) u();
    else unlisten = u;
  });
  return () => {
    cancelled = true;
    unlisten?.();
  };
}

export const tauriBackend: Backend = {
  getBootstrap: () => call("get_bootstrap"),
  updateAppSettings: (patch) => call("update_app_settings", { patch }),
  listProfiles: () => call("list_profiles"),
  createProfile: (name, template) => call("create_profile", { name, template }),
  renameProfile: (id, name) => call("rename_profile", { id, name }),
  duplicateProfile: (id, name) => call("duplicate_profile", { id, name }),
  deleteProfile: (id) => call("delete_profile", { id }),
  setActiveProfile: (id) => call("set_active_profile", { id }),
  updateProfileSettings: (id, settings) => call("update_profile_settings", { id, settings }),
  listProfileTemplates: () => call("list_profile_templates"),
  getEngineStatus: () => call("get_engine_status"),
  listDevices: (kind) => call("list_devices", { kind }),
  getSystemSnapshot: () => call("get_system_snapshot"),
  getHardwareInfo: () => call("get_hardware_info"),
  runSecureStorageSelfTest: () => call("run_secure_storage_self_test"),
  startStream: (request) => call("start_stream", { request }),
  stopStream: () => call("stop_stream"),
  getStreamStats: () => call("get_stream_stats"),
  setPreview: (enabled) => call("set_preview", { enabled }),
  getAudioLevels: () => call("get_audio_levels"),
  setStudioMode: (enabled) => call("set_studio_mode", { enabled }),
  setStudioScene: (id) => call("set_studio_scene", { id }),
  studioTransition: () => call("studio_transition"),
  studioPreviewUrl: (nonce) => (isTauri() ? `${convertFileSrc("studio", "preview")}?n=${nonce}` : null),
  startRecording: () => call("start_recording"),
  stopRecording: () => call("stop_recording"),
  getRecordingStatus: () => call("get_recording_status"),
  listRecordings: () => call("list_recordings"),
  openRecording: (id, inFolder) => call("open_recording", { id, inFolder }),
  removeRecording: (id) => call("remove_recording", { id }),
  startReplayBuffer: () => call("start_replay_buffer"),
  stopReplayBuffer: () => call("stop_replay_buffer"),
  saveReplay: () => call("save_replay"),
  getReplayStatus: () => call("get_replay_status"),
  previewUrl: (nonce) => (isTauri() ? `${convertFileSrc("frame", "preview")}?n=${nonce}` : null),
  getScenes: () => call("get_scenes"),
  createScene: (name) => call("create_scene", { name: name ?? null }),
  renameScene: (id, name) => call("rename_scene", { id, name }),
  duplicateScene: (id, name) => call("duplicate_scene", { id, name }),
  deleteScene: (id) => call("delete_scene", { id }),
  reorderScenes: (ids) => call("reorder_scenes", { ids }),
  setActiveScene: (id) => call("set_active_scene", { id }),
  addSceneItem: (sceneId, source, name) => call("add_scene_item", { sceneId, source, name: name ?? null }),
  addMixerChannels: (channels) => call("add_mixer_channels", { channels }),
  updateSceneItem: (id, patch) => call("update_scene_item", { id, patch }),
  removeSceneItem: (id) => call("remove_scene_item", { id }),
  reorderSceneItems: (sceneId, ids) => call("reorder_scene_items", { sceneId, ids }),
  arrangeSceneItems: (sceneId, placed) => call("arrange_scene_items", { sceneId, placed }),
  updateLayerFolder: (sceneId, folder, { visible = null, locked = null }) => call("update_layer_folder", { sceneId, folder, visible, locked }),
  restoreSceneItems: (sceneId, items) => call("restore_scene_items", { sceneId, items }),
  profileWaits: () => call("profile_waits"),
  getSceneLayout: (sceneId) => call("get_scene_layout", { sceneId }),
  createCollection: (name) => call("create_collection", { name }),
  renameCollection: (id, name) => call("rename_collection", { id, name }),
  deleteCollection: (id) => call("delete_collection", { id }),
  setActiveCollection: (id) => call("set_active_collection", { id }),
  setSceneFolder: (id, folder) => call("set_scene_folder", { id, folder }),
  listPlatforms: () => call("list_platforms"),
  listDestinations: () => call("list_destinations"),
  createDestination: (input, streamKey) => call("create_destination", { input, streamKey }),
  updateDestination: (id, input, streamKey) => call("update_destination", { id, input, streamKey }),
  setDestinationEnabled: (id, enabled) => call("set_destination_enabled", { id, enabled }),
  deleteDestination: (id) => call("delete_destination", { id }),
  goLive: (ids) => call("go_live", { ids: ids ?? null }),
  endLive: (ids) => call("end_live", { ids: ids ?? null }),
  getLiveStatus: () => call("get_live_status"),
  listStreamSessions: () => call("list_stream_sessions"),
  deleteStreamSession: (id) => call("delete_stream_session", { id }),
  getBot: () => call("get_bot"),
  botConnect: (platform, channel) => call("bot_connect", { platform, channel: channel ?? null }),
  botDisconnect: (platform) => call("bot_disconnect", { platform }),
  getChatLog: (after) => call("get_chat_log", { after }),
  botSay: (text, platform) => call("bot_say", { text, platform: platform ?? null }),
  getStreamInfo: () => call("get_stream_info"),
  searchStreamCategories: (platform, query) => call("search_stream_categories", { platform, query }),
  setStreamInfo: (platform, title, categoryId) => call("set_stream_info", { platform, title, categoryId }),
  botTestMessage: (text, role) => call("bot_test_message", { text, role }),
  botSetCredentials: (platform, clientId, secret) => call("bot_set_credentials", { platform, clientId, secret }),
  botSetOption: (platform, key, value) => call("bot_set_option", { platform, key, value }),
  botStartSignIn: (platform) => call("bot_start_sign_in", { platform }),
  botCancelSignIn: (platform) => call("bot_cancel_sign_in", { platform }),
  botSignOut: (platform) => call("bot_sign_out", { platform }),
  facebookChoosePage: (pageId) => call("facebook_choose_page", { pageId }),
  createBotCommand: (input) => call("create_bot_command", { input }),
  updateBotCommand: (id, input) => call("update_bot_command", { id, input }),
  deleteBotCommand: (id) => call("delete_bot_command", { id }),
  createBotTimer: (input) => call("create_bot_timer", { input }),
  updateBotTimer: (id, input) => call("update_bot_timer", { id, input }),
  deleteBotTimer: (id) => call("delete_bot_timer", { id }),
  setBotModeration: (config) => call("set_bot_moderation", { config }),
  setBotLoyalty: (config) => call("set_bot_loyalty", { config }),
  listBotPoints: (search) => call("list_bot_points", { search }),
  setBotPoints: (platform, userId, points, search) => call("set_bot_points", { platform, userId, points, search }),
  resetBotPoints: () => call("reset_bot_points"),
  startGiveaway: (input) => call("start_giveaway", { input }),
  closeGiveaway: (id) => call("close_giveaway", { id }),
  drawGiveaway: (id) => call("draw_giveaway", { id }),
  listGiveaways: () => call("list_giveaways"),
  deleteGiveaway: (id) => call("delete_giveaway", { id }),
  async openExternal(url) {
    if (!isTauri()) throw new BackendError(NOT_IN_DESKTOP);
    const { openUrl } = await import("@tauri-apps/plugin-opener");
    await openUrl(url);
  },
  getAutomation: () => call("get_automation"),
  createWorkflow: (input) => call("create_workflow", { input }),
  updateWorkflow: (id, input) => call("update_workflow", { id, input }),
  setWorkflowEnabled: (id, enabled) => call("set_workflow_enabled", { id, enabled }),
  deleteWorkflow: (id) => call("delete_workflow", { id }),
  runWorkflow: (id) => call("run_workflow", { id }),
  setAutomationVar: (name, value) => call("set_automation_var", { name, value }),
  deleteAutomationVar: (name) => call("delete_automation_var", { name }),
  clearAutomationRuns: () => call("clear_automation_runs"),
  workflowWebhook: (id, regenerate) => call("workflow_webhook", { id, regenerate }),
  onScenesChanged: (cb) => subscribe("scenes-changed", () => cb()),
  onOverlayChanged: (cb) => subscribe<string>("overlay-changed", cb),
  updateStatus: () => call("update_status"),
  checkForUpdates: () => call("check_for_updates"),
  installUpdate: () => call("install_update"),
  onUpdateAvailable: (cb) => subscribe("update-available", cb),
  onUpdateProgress: (cb) => subscribe("update-progress", cb),
  backupOverview: () => call("backup_overview"),
  async saveBackupFile(viewers) {
    if (!isTauri()) throw new BackendError(NOT_IN_DESKTOP);
    const day = new Date().toLocaleDateString("sv-SE");
    const path = await saveDialog({ defaultPath: `Rogue Studio ${day}.rogue-backup.json`, filters: [{ name: "Rogue Studio backup", extensions: ["json"] }] });
    if (!path) return false;
    await call("save_backup_file", { path, viewers });
    return true;
  },
  async lookAtBackupFile() {
    if (!isTauri()) throw new BackendError(NOT_IN_DESKTOP);
    const path = await openDialog({ multiple: false, directory: false, filters: [{ name: "Rogue Studio backup", extensions: ["json"] }] });
    if (!path || Array.isArray(path)) return null;
    return { path, summary: await call<BackupSummary>("look_at_backup_file", { path }) };
  },
  restoreBackupFile: (path) => call("restore_backup_file", { path }),
  onlineSignIn: () => call("online_sign_in"),
  onlineCancelSignIn: () => call("online_cancel_sign_in"),
  onlineSignOut: () => call("online_sign_out"),
  onlineBackups: () => call("online_backups"),
  saveBackupOnline: () => call("save_backup_online"),
  lookAtOnlineBackup: (id) => call("look_at_online_backup", { id }),
  restoreOnlineBackup: (id) => call("restore_online_backup", { id }),
  deleteOnlineBackup: (id) => call("delete_online_backup", { id }),
  comingUp: () => call("coming_up"),
  openComingUp: (id) => call("open_coming_up", { id }),
  crashReports: () => call("crash_reports"),
  readCrashReport: (id) => call("read_crash_report", { id }),
  deleteCrashReport: (id) => call("delete_crash_report", { id }),
  dismissCrashNotice: () => call("dismiss_crash_notice"),
  openCrashFolder: () => call("open_crash_folder"),
  reportCrash: (id) => call("report_crash", { id }),
  about: () => call("about"),
  openDownloadPage: () => call("open_download_page"),
  legalText: (which) => call("legal_text", { which }),
  getIntegrations: () => call("get_integrations"),
  saveIntegration: (service, options, secrets) => call("save_integration", { service, options, secrets }),
  setIntegrationEnabled: (service, enabled) => call("set_integration_enabled", { service, enabled }),
  integrationSignIn: (service) => call("integration_sign_in", { service }),
  integrationCancelSignIn: (service) => call("integration_cancel_sign_in", { service }),
  integrationSignOut: (service) => call("integration_sign_out", { service }),
  integrationTest: (service) => call("integration_test", { service }),
  integrationCatalog: (service) => call("integration_catalog", { service }),
  onIntegrationsChanged: (cb) => subscribe("integrations-changed", () => cb()),
  getStreamDeck: () => call("get_stream_deck"),
  answerPairing: (id, allow) => call("answer_pairing", { id, allow }),
  removeController: (id) => call("remove_controller", { id }),
  installStreamDeckPlugin: () => call("install_stream_deck_plugin"),
  onStreamDeckChanged: (cb) => subscribe("stream-deck-changed", () => cb()),
  listPlugins: () => call("list_plugins"),
  inspectPlugin: (source) => call("inspect_plugin", "path" in source ? { path: source.path, example: null } : { path: null, example: source.example }),
  installPlugin: (sha256) => call("install_plugin", { sha256 }),
  setPluginEnabled: (id, enabled) => call("set_plugin_enabled", { id, enabled }),
  restartPlugin: (id) => call("restart_plugin", { id }),
  uninstallPlugin: (id) => call("uninstall_plugin", { id }),
  savePluginSettings: (id, values, secrets) => call("save_plugin_settings", { id, values, secrets }),
  pluginLog: (id) => call("plugin_log", { id }),
  clearPluginLog: (id) => call("clear_plugin_log", { id }),
  pluginWidget: (id, widget) => call("plugin_widget", { id, widget }),
  onPluginLog: (cb) => subscribe("plugin-log", cb),
  getVoice: () => call("get_voice"),
  setVoiceSettings: (settings) => call("set_voice_settings", { settings }),
  listMicrophones: () => call("list_microphones"),
  checkVoicePhrases: (phrases) => call("check_voice_phrases", { phrases }),
  downloadVoiceModel: (language) => call("download_voice_model", { language }),
  cancelVoiceDownload: () => call("cancel_voice_download"),
  deleteVoiceModel: (language) => call("delete_voice_model", { language }),
  clearVoiceLog: () => call("clear_voice_log"),
  onVoiceStatus: (cb) => subscribe<VoiceStatus>("voice-status", cb),
  onVoiceHeard: (cb) => subscribe<HeardEntry>("voice-heard", cb),
  listOverlays: () => call("list_overlays"),
  getOverlay: (id) => call("get_overlay", { id }),
  createOverlay: (name, width, height, template) => call("create_overlay", { name, width, height, template }),
  saveOverlay: (overlay) => call("save_overlay", { overlay }),
  duplicateOverlay: (id, name) => call("duplicate_overlay", { id, name }),
  deleteOverlay: (id) => call("delete_overlay", { id }),
  overlayRuntime: () => call("overlay_runtime"),
  overlayTestAlert: (overlayId, kind) => call("overlay_test_alert", { overlayId, kind }),
  overlayClearAlerts: () => call("overlay_clear_alerts"),
  async pickFiles(kind) {
    if (!isTauri()) throw new BackendError(NOT_IN_DESKTOP);
    const filters = [
      kind === "image" ? { name: "Images", extensions: IMAGE_FILES } : { name: "Videos and sound", extensions: [...VIDEO_FILES, ...SOUND_FILES] },
      { name: "All files", extensions: ["*"] },
    ];
    return (await openDialog({ multiple: true, directory: false, filters })) ?? [];
  },
  async pickFolder() {
    if (!isTauri()) throw new BackendError(NOT_IN_DESKTOP);
    return openDialog({ multiple: false, directory: true });
  },
  async listScreens() {
    if (!isTauri()) return [];
    return (await availableMonitors()).map((m, i) => ({ w: even(m.size.width), h: even(m.size.height), name: `screen ${i + 1}` }));
  },
  onFileDrop(cb) {
    if (!isTauri()) return () => {};
    let off = () => {};
    let stopped = false;
    void getCurrentWebview()
      .onDragDropEvent(({ payload: p }) => cb(p.type === "drop" ? { type: "drop", paths: p.paths } : { type: p.type === "leave" ? "leave" : "over" }))
      .then((un) => (stopped ? un() : (off = un)));
    return () => {
      stopped = true;
      off();
    };
  },
  async pickFile(kind) {
    if (!isTauri()) throw new BackendError(NOT_IN_DESKTOP);
    const filters =
      kind === "image"
        ? [{ name: "Images", extensions: IMAGE_FILES }]
        : kind === "media"
          ? [
              { name: "Videos and sound", extensions: [...VIDEO_FILES, ...SOUND_FILES] },
              { name: "All files", extensions: ["*"] },
            ]
        : kind === "sound"
          ? [{ name: "Sounds", extensions: SOUND_FILES }]
        : kind === "plugin"
          ? [{ name: "Rogue Studio plugins", extensions: ["rogueplugin", "zip"] }]
          : [{ name: "Text files", extensions: ["txt"] }, { name: "All files", extensions: ["*"] }];
    const path = await openDialog({ multiple: false, directory: false, filters });
    return !path || Array.isArray(path) ? null : path;
  },
  async exportCollection(id, suggestedName) {
    if (!isTauri()) throw new BackendError(NOT_IN_DESKTOP);
    const path = await saveDialog({ defaultPath: `${suggestedName}.rogue-scenes.json`, filters: [{ name: "Rogue Studio scenes", extensions: ["json"] }] });
    if (!path) return false;
    await call("export_collection_to_file", { id, path });
    return true;
  },
  async importCollection() {
    if (!isTauri()) throw new BackendError(NOT_IN_DESKTOP);
    const path = await openDialog({ multiple: false, directory: false, filters: [{ name: "Rogue Studio scenes", extensions: ["json"] }] });
    if (!path || Array.isArray(path)) return null;
    return call("import_collection_from_file", { path });
  },
  onEngineStatus(cb) {
    if (!isTauri()) return () => {};
    let unlisten: (() => void) | null = null;
    let cancelled = false;
    listen<EngineStatus>("engine-status", (e) => cb(e.payload)).then((u) => {
      if (cancelled) u();
      else unlisten = u;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  },
};
