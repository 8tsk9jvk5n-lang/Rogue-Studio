// What each integration is for, in the words the page uses.

import type { IntegrationId } from "../../lib/types";

export type PageId = IntegrationId | "streamDeck";

export interface ServiceText {
  name: string;
  /** One line for the list. */
  short: string;
  about: string;
  /** What it adds, and where to use it. */
  gives: string[];
  /** Label of the test button; none when there is nothing to try from here. */
  test?: string;
}

export const GROUPS: { title: string; items: PageId[] }[] = [
  { title: "Controls", items: ["streamDeck"] },
  { title: "Heart rate", items: ["pulsoid", "hypeRate"] },
  { title: "Tips", items: ["streamlabs", "streamElements"] },
  { title: "Charity", items: ["tiltify", "donorDrive"] },
  { title: "Viewers in your game", items: ["crowdControl"] },
  { title: "Other apps", items: ["streamerBot", "vtubeStudio", "discord"] },
];

const HEART = ["Overlays: a Heart rate widget, and {heartRate} in any text", "Automation: a Heart rate trigger and condition, and {heartRate} in messages", "Bot commands: {heartRate} in a response, like !heart"];
const TIPS = ["Overlays: tips in Alerts and Recent events", "Automation: the trigger \"Follow, sub, tip…\" with {user}, {amount} and {message}"];
const CHARITY = ["Overlays: donations in Alerts and Recent events; {charityRaised} and {charityGoal} in any text", "Automation: the trigger \"Follow, sub, tip…\" with a minimum amount"];

export const SERVICES: Record<PageId, ServiceText> = {
  streamDeck: {
    name: "Elgato Stream Deck",
    short: "Buttons for everything",
    about: "Keys that go live, record, switch scenes, mute, run workflows and save replays, and that show your death count, heart rate or live time.",
    gives: [],
  },
  pulsoid: { name: "Pulsoid", short: "Heart rate", about: "Your heart rate from a watch or chest strap, through the Pulsoid app.", gives: HEART, test: "Show 120 bpm for a moment" },
  hypeRate: { name: "HypeRate", short: "Heart rate", about: "Your heart rate from a watch or chest strap, through the HypeRate app. If Pulsoid is on too, the newest reading counts.", gives: HEART, test: "Show 120 bpm for a moment" },
  streamlabs: { name: "Streamlabs", short: "Tips and charity", about: "Tips and Streamlabs Charity donations. Follows and subs already come from your platforms, so they aren't taken from here twice.", gives: TIPS, test: "Send a test tip" },
  streamElements: { name: "StreamElements", short: "Tips", about: "Tips from your StreamElements tip page. With tip moderation on, a tip shows once you allow it.", gives: TIPS, test: "Send a test tip" },
  tiltify: { name: "Tiltify", short: "Charity campaigns", about: "Donations to your Tiltify campaign and its total, checked every 10 seconds.", gives: CHARITY, test: "Send a test donation" },
  donorDrive: { name: "Extra Life / DonorDrive", short: "Charity events", about: "Donations to your Extra Life page, or any other DonorDrive event. New ones appear within about half a minute: the service allows one request every 15 seconds.", gives: CHARITY, test: "Send a test donation" },
  crowdControl: {
    name: "Crowd Control",
    short: "Effects viewers send",
    about: "Shows and reacts to the effects viewers send into your game. Keep using the Crowd Control app for the game itself.",
    gives: ["Overlays: effects in Alerts and Recent events", "Automation: the trigger \"Follow, sub, tip…\" › Crowd Control effects, for any effect or one by name; add \"Play a sound\" or \"Switch scene\""],
    test: "Send a test effect",
  },
  streamerBot: {
    name: "Streamer.bot",
    short: "Run and react to actions",
    about: "Connects to Streamer.bot's WebSocket server on your computer or network.",
    gives: ["Automation: the step \"Run a Streamer.bot action\"", "Automation: a trigger when Streamer.bot runs an action or sends a custom event"],
  },
  vtubeStudio: {
    name: "VTube Studio",
    short: "Hotkeys, expressions, models",
    about: "Controls your model. The first time, VTube Studio asks whether Rogue Studio may connect: press Allow there.",
    gives: ["Automation: steps for hotkeys, expressions and switching models, for example an angry face on every death"],
  },
  discord: { name: "Discord", short: "Post to a channel", about: "Posts to one Discord channel through a webhook.", gives: ["Automation: the step \"Post to Discord\"; the \"Announce on Discord\" template posts when you go live"], test: "Post a test message" },
};
