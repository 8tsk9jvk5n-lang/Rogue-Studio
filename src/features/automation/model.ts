// Labels, defaults and starting templates for the automation editor.

import type { Action, ActionType, Condition, ConditionType, Trigger, TriggerType, WorkflowInput } from "../../lib/types";

export const TRIGGERS: { type: TriggerType; label: string; hint: string }[] = [
  { type: "chatCommand", label: "Chat command", hint: "Someone types a command like !brb in any connected chat" },
  { type: "chatKeyword", label: "Chat message contains…", hint: "A chat message contains some text" },
  { type: "activity", label: "Follow, sub, tip, raid, effect…", hint: "Something viewers did: follows, subs, raids, tips, donations, Crowd Control effects" },
  { type: "streamStarted", label: "Stream started", hint: "You went live" },
  { type: "streamStopped", label: "Stream ended", hint: "Your stream ended" },
  { type: "recordingStarted", label: "Recording started", hint: "" },
  { type: "recordingStopped", label: "Recording stopped", hint: "" },
  { type: "sceneChanged", label: "Scene changed", hint: "The live scene changed" },
  { type: "hotkey", label: "Hotkey", hint: "A keyboard shortcut, also while a game has focus" },
  { type: "heartRate", label: "Heart rate", hint: "Your heart rate goes above or below a limit (Pulsoid, HypeRate)" },
  { type: "streamerBot", label: "Streamer.bot", hint: "Streamer.bot runs an action or sends a custom event" },
  { type: "webhook", label: "Webhook", hint: "A signed request from a script or tool on this computer" },
  { type: "interval", label: "Every few minutes", hint: "On a timer" },
  { type: "voiceCommand", label: "Voice command", hint: 'You say a phrase, like "death counter add one"' },
  { type: "pluginEvent", label: "Plugin event", hint: "Something a plugin reports, like a finished poll" },
];

export const CONDITIONS: { type: ConditionType; label: string }[] = [
  { type: "live", label: "Live or not" },
  { type: "scene", label: "Current scene" },
  { type: "variable", label: "Variable" },
  { type: "timeBetween", label: "Time of day" },
  { type: "platform", label: "From a platform" },
  { type: "heartRate", label: "Heart rate" },
];

export const ACTIONS: { type: ActionType; label: string }[] = [
  { type: "switchScene", label: "Switch scene" },
  { type: "sourceVisibility", label: "Show or hide a source" },
  { type: "sourceMute", label: "Mute or unmute a source" },
  { type: "widgetVisibility", label: "Show or hide an overlay widget" },
  { type: "adjustGoal", label: "Change a goal" },
  { type: "sendChat", label: "Send a chat message" },
  { type: "showAlert", label: "Show an alert" },
  { type: "playSound", label: "Play a sound" },
  { type: "wait", label: "Wait" },
  { type: "startRecording", label: "Start recording" },
  { type: "stopRecording", label: "Stop recording" },
  { type: "saveReplay", label: "Save replay" },
  { type: "startStream", label: "Go live" },
  { type: "stopStream", label: "End stream" },
  { type: "setVariable", label: "Set a variable" },
  { type: "streamerBotAction", label: "Run a Streamer.bot action" },
  { type: "vtubeHotkey", label: "VTube Studio hotkey" },
  { type: "vtubeExpression", label: "VTube Studio expression" },
  { type: "vtubeModel", label: "VTube Studio model" },
  { type: "discordMessage", label: "Post to Discord" },
  { type: "pluginAction", label: "Plugin step" },
];

export const PLATFORMS = [
  { value: "twitch", label: "Twitch" },
  { value: "youtube", label: "YouTube" },
  { value: "kick", label: "Kick" },
  { value: "facebook", label: "Facebook" },
];

export function defaultTrigger(t: TriggerType): Trigger {
  switch (t) {
    case "chatCommand":
      return { type: t, command: "", minRole: "everyone" };
    case "chatKeyword":
      return { type: t, text: "", minRole: "everyone" };
    case "activity":
      return { type: t, kind: "raid", minAmount: 0, contains: "" };
    case "heartRate":
      return { type: t, above: true, bpm: 140 };
    case "streamerBot":
      return { type: t, custom: false, name: "" };
    case "sceneChanged":
      return { type: t, sceneId: null };
    case "hotkey":
      return { type: t, accelerator: "" };
    case "interval":
      return { type: t, minutes: 15, onlyWhenLive: true };
    case "voiceCommand":
      return { type: t, phrases: [""] };
    case "pluginEvent":
      return { type: t, pluginId: "", event: "" };
    default:
      return { type: t } as Trigger;
  }
}

export function defaultCondition(t: ConditionType, firstScene = ""): Condition {
  switch (t) {
    case "live":
      return { type: t, live: true };
    case "scene":
      return { type: t, sceneId: firstScene, is: true };
    case "variable":
      return { type: t, name: "", op: "eq", value: "" };
    case "timeBetween":
      return { type: t, from: "18:00", to: "23:59" };
    case "platform":
      return { type: t, platform: "twitch" };
    case "heartRate":
      return { type: t, op: "ge", bpm: 120 };
  }
}

export function defaultAction(t: ActionType, firstScene = ""): Action {
  switch (t) {
    case "switchScene":
      return { type: t, sceneId: firstScene };
    case "sourceVisibility":
      return { type: t, sceneId: firstScene, itemId: "", visible: "toggle" };
    case "sourceMute":
      return { type: t, sceneId: firstScene, itemId: "", muted: "toggle" };
    case "widgetVisibility":
      return { type: t, overlayId: "", widgetId: "", visible: "toggle" };
    case "adjustGoal":
      return { type: t, overlayId: "", widgetId: "", op: "add", amount: "1" };
    case "sendChat":
      return { type: t, text: "", platform: null };
    case "wait":
      return { type: t, seconds: 5 };
    case "setVariable":
      return { type: t, name: "", op: "set", value: "" };
    case "pluginAction":
      return { type: t, pluginId: "", action: "", params: {} };
    case "showAlert":
      return { type: t, overlayId: "", widgetId: "", text: "" };
    case "playSound":
      return { type: t, path: "", volume: 80, output: "auto" };
    case "streamerBotAction":
      return { type: t, actionId: "", name: "", args: {} };
    case "vtubeHotkey":
      return { type: t, hotkeyId: "", name: "" };
    case "vtubeExpression":
      return { type: t, file: "", active: "toggle" };
    case "vtubeModel":
      return { type: t, modelId: "", name: "" };
    case "discordMessage":
      return { type: t, text: "", mentions: false };
    default:
      return { type: t } as Action;
  }
}

export type TemplateId = "blank" | "raid" | "brb" | "deaths" | "voiceDeaths" | "voiceBrb" | "startRecording" | "heartHigh" | "thankTip" | "discordLive";

export const TEMPLATES: { id: TemplateId; label: string; hint: string }[] = [
  { id: "raid", label: "Thank raiders", hint: "When someone raids: thank them in chat and give them a shout-out" },
  { id: "brb", label: "Be right back", hint: "Ctrl+Shift+B switches to a scene you choose" },
  { id: "deaths", label: "Death counter", hint: "Moderators type !death to count deaths; !deaths shows the count" },
  { id: "voiceDeaths", label: "Voice death counter", hint: 'Say "death counter add one" (or any number); "death counter reset" starts over' },
  { id: "voiceBrb", label: "Voice: be right back", hint: 'Say "be right back" to switch to a scene you choose' },
  { id: "startRecording", label: "Record every stream", hint: "Start recording when you go live" },
  { id: "heartHigh", label: "Heart rate too high", hint: "At 140 bpm, tell chat (add a scene or an alert); needs Pulsoid or HypeRate" },
  { id: "thankTip", label: "Thank tippers", hint: "When someone tips through Streamlabs or StreamElements: thank them in chat" },
  { id: "discordLive", label: "Announce on Discord", hint: "Post to your Discord channel when you go live" },
  { id: "blank", label: "Blank", hint: "Start from scratch" },
];

export function templateInput(id: TemplateId, firstScene: string): WorkflowInput[] {
  const base = { enabled: true, conditions: [], cooldownSecs: 0 };
  switch (id) {
    case "raid":
      return [{ ...base, name: "Thank raiders", trigger: { type: "activity", kind: "raid", minAmount: 0, contains: "" }, actions: [{ type: "sendChat", text: "Thank you for the raid, {user}! Welcome, raiders! Go follow {user} too.", platform: null }] }];
    case "brb":
      return [{ ...base, name: "Be right back", trigger: { type: "hotkey", accelerator: "CommandOrControl+Shift+B" }, actions: [{ type: "switchScene", sceneId: firstScene }] }];
    case "deaths":
      return [
        {
          ...base,
          name: "Count a death",
          cooldownSecs: 5,
          trigger: { type: "chatCommand", command: "death", minRole: "moderator" },
          actions: [
            { type: "setVariable", name: "deaths", op: "add", value: "1" },
            { type: "sendChat", text: "Deaths: {var.deaths}", platform: null },
          ],
        },
        { ...base, name: "Show deaths", cooldownSecs: 10, trigger: { type: "chatCommand", command: "deaths", minRole: "everyone" }, actions: [{ type: "sendChat", text: "Deaths so far: {var.deaths}", platform: null }] },
      ];
    case "voiceDeaths":
      return [
        {
          ...base,
          name: "Voice: add deaths",
          trigger: { type: "voiceCommand", phrases: ["death counter add {number}", "death counter plus {number}"] },
          actions: [{ type: "setVariable", name: "deaths", op: "add", value: "{number}" }],
        },
        { ...base, name: "Voice: reset deaths", trigger: { type: "voiceCommand", phrases: ["death counter reset"] }, actions: [{ type: "setVariable", name: "deaths", op: "set", value: "0" }] },
      ];
    case "voiceBrb":
      return [{ ...base, name: "Voice: be right back", trigger: { type: "voiceCommand", phrases: ["be right back"] }, actions: [{ type: "switchScene", sceneId: firstScene }] }];
    case "heartHigh":
      return [{ ...base, name: "Heart rate too high", cooldownSecs: 60, trigger: { type: "heartRate", above: true, bpm: 140 }, actions: [{ type: "sendChat", text: "My heart is at {heartRate} bpm!", platform: null }] }];
    case "thankTip":
      return [{ ...base, name: "Thank tippers", trigger: { type: "activity", kind: "tip", minAmount: 0, contains: "" }, actions: [{ type: "sendChat", text: "Thank you for the {amount}, {user}!", platform: null }] }];
    case "discordLive":
      return [{ ...base, name: "Announce on Discord", cooldownSecs: 600, trigger: { type: "streamStarted" }, actions: [{ type: "discordMessage", text: "I'm live! Come say hi: https://twitch.tv/your-channel", mentions: false }] }];
    case "startRecording":
      return [{ ...base, name: "Record every stream", trigger: { type: "streamStarted" }, actions: [{ type: "startRecording" }] }];
    case "blank":
      return [{ ...base, name: "New workflow", trigger: { type: "chatCommand", command: "hello", minRole: "everyone" }, actions: [{ type: "sendChat", text: "Hello, {user}!", platform: null }] }];
  }
}

export const PLACEHOLDER_HELP = "Placeholders: {user}, {message}, {amount}, {number} (also the number you said), {platform}, {args}, {1}, {2}…, {var.NAME}, {payload.field} (webhooks, tips, effects), {heartRate}, {charityRaised}.";
