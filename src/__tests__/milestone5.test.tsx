import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderApp } from "../test/render";

const nav = () => within(screen.getByRole("navigation", { name: "Main" }));

async function openBot(tab?: string, pro = false) {
  const r = renderApp({ engineReady: true });
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  if (pro) await r.user.click(within(screen.getAllByRole("radiogroup", { name: "Interface mode" })[0]).getByRole("radio", { name: "Pro" }));
  await r.user.click(nav().getByRole("button", { name: /Bot & Commands/ }));
  await screen.findByRole("tablist", { name: "Bot sections" });
  if (tab) await r.user.click(screen.getByRole("tab", { name: tab }));
  return r;
}

const card = (name: string) => within(screen.getByRole("region", { name: `${name} chat` }));

describe("bot connections", () => {
  it("connects Twitch read-only without sign-in and explains why replies are off", async () => {
    const { user, db } = await openBot();
    await user.type(card("Twitch").getByLabelText("Channel"), "#RogueChannel");
    await user.click(card("Twitch").getByRole("button", { name: "Connect" }));
    await waitFor(() => expect(db.bot.platforms.twitch.settings.channel).toBe("roguechannel"));
    expect(await card("Twitch").findByText("Connected, read-only")).toBeInTheDocument();
    expect(screen.getByLabelText("Message to send as the bot")).toBeDisabled();
    const log = within(screen.getByRole("log", { name: "Chat activity" }));
    expect(await log.findByText(/Joined twitch chat read-only/)).toBeInTheDocument();
    expect(log.getByText("Twitch")).toBeInTheDocument();
  });

  it("shows a platform's own error in its card", async () => {
    const { user } = await openBot();
    await user.type(card("Twitch").getByLabelText("Channel"), "no spaces allowed");
    await user.click(card("Twitch").getByRole("button", { name: "Connect" }));
    expect(await card("Twitch").findByRole("alert")).toHaveTextContent(/Enter a Twitch channel name/);
  });

  it("signs in to Twitch with a device code and talks in chat", async () => {
    const { user, db } = await openBot();
    const tw = card("Twitch");
    await user.click(tw.getByRole("button", { name: /Sign in so the bot can reply and moderate/ }));
    await user.type(tw.getByLabelText("Client ID"), "abcdefghij0123456789xyz");
    await user.click(tw.getByRole("button", { name: "Sign in with Twitch" }));
    const box = within(await screen.findByLabelText("Twitch sign-in code"));
    expect(box.getByText("ABCD-EFGH")).toBeInTheDocument();
    await user.click(box.getByRole("button", { name: /Open twitch\.tv\/activate/ }));
    expect(db.bot.opened[0]).toMatch(/^https:\/\/www\.twitch\.tv\/activate/);
    // Twitch approves: the backend flips to done and the page reloads the overview.
    Object.assign(db.bot.platforms.twitch, { signedIn: true, signIn: { state: "done", login: "roguebot" } });
    db.bot.platforms.twitch.settings.login = "roguebot";
    await waitFor(() => expect(card("Twitch").getByText(/Signed in as/)).toHaveTextContent("Signed in as roguebot"), { timeout: 3000 });
    await user.type(card("Twitch").getByLabelText("Channel"), "rogue");
    await user.click(card("Twitch").getByRole("button", { name: "Connect" }));
    expect(await card("Twitch").findByText("Connected")).toBeInTheDocument();
    await user.type(screen.getByLabelText("Message to send as the bot"), "Hello chat");
    await user.click(screen.getByRole("button", { name: "Send" }));
    await waitFor(() => expect(db.bot.said).toEqual([["twitch", "Hello chat"]]));
  });

  it("YouTube needs sign-in with a client secret before connecting", async () => {
    const { user, db } = await openBot();
    const yt = card("YouTube");
    expect(yt.getByRole("button", { name: "Connect" })).toBeDisabled();
    await user.click(yt.getByRole("button", { name: /Sign in so the bot can join this chat/ }));
    await user.type(yt.getByLabelText("Client ID"), "123-abc.apps.googleusercontent.com");
    await user.click(yt.getByRole("button", { name: "Sign in with YouTube" }));
    expect(await yt.findByRole("alert")).toHaveTextContent("Enter the client secret too.");
    expect(yt.getByLabelText("Client secret")).toHaveAttribute("type", "password");
    await user.type(yt.getByLabelText("Client secret"), "GOCSPX-secret");
    await user.click(yt.getByRole("button", { name: "Sign in with YouTube" }));
    expect(await screen.findByLabelText("YouTube sign-in code")).toHaveTextContent("google.com/device");
    expect(db.bot.platforms.youtube.secret).toBe("GOCSPX-secret");
    expect(document.body.textContent).not.toContain("GOCSPX-secret");
    Object.assign(db.bot.platforms.youtube, { signedIn: true, signIn: { state: "done", login: "Rogue Channel" } });
    db.bot.platforms.youtube.settings.login = "Rogue Channel";
    await waitFor(() => expect(card("YouTube").getByRole("button", { name: "Connect" })).toBeEnabled(), { timeout: 3000 });
    await user.click(card("YouTube").getByRole("button", { name: "Connect" }));
    expect(await card("YouTube").findByText("Connected")).toBeInTheDocument();
    expect(card("YouTube").getByText(/daily quota/)).toBeInTheDocument();
  });

  it("Kick sign-in opens the browser and explains the chat feed", async () => {
    const { user, db } = await openBot();
    const k = card("Kick");
    expect(k.getByText(/public chat feed that kick\.com's own website uses/)).toBeInTheDocument();
    await user.click(k.getByRole("button", { name: /Sign in so the bot can reply and moderate/ }));
    expect(k.getByText(/http:\/\/localhost:39581\/callback/)).toBeInTheDocument();
    await user.type(k.getByLabelText("Client ID"), "01KICKCLIENTID");
    await user.type(k.getByLabelText("Client secret"), "kicksecret");
    await user.click(k.getByRole("button", { name: "Sign in with Kick" }));
    expect(await k.findByText(/Approve Rogue Studio in your browser/)).toBeInTheDocument();
    expect(db.bot.opened.at(-1)).toMatch(/^https:\/\/id\.kick\.com\/oauth\/authorize/);
  });

  it("Facebook asks which Page the bot speaks as", async () => {
    const r = renderApp({ engineReady: true });
    r.db.bot.platforms.facebook.signIn = { state: "choosePage", pages: [{ id: "p1", name: "Rogue Page" }, { id: "p2", name: "Side Page" }] };
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    await r.user.click(nav().getByRole("button", { name: /Bot & Commands/ }));
    const fb = within(await screen.findByRole("region", { name: "Facebook chat" }));
    await r.user.selectOptions(fb.getByLabelText("Page the bot speaks as"), "p2");
    await r.user.click(fb.getByRole("button", { name: "Use this Page" }));
    expect(await fb.findByText(/^Page:/)).toHaveTextContent("Page: Side Page");
    expect(r.db.bot.platforms.facebook.settings.extra.pageId).toBe("p2");
    expect(fb.getByRole("button", { name: "Connect" })).toBeEnabled();
  });

  it("explains why TikTok is not available", async () => {
    await openBot();
    expect(card("TikTok").getByText(/offers no API for apps to read or post LIVE chat/)).toBeInTheDocument();
  });

  it("sends to one chat or all of them", async () => {
    const r = renderApp({ engineReady: true });
    for (const id of ["twitch", "kick"] as const) Object.assign(r.db.bot.platforms[id], { signedIn: true, chatState: { state: "joined", readOnly: false } });
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    await r.user.click(nav().getByRole("button", { name: /Bot & Commands/ }));
    await r.user.type(await screen.findByLabelText("Message to send as the bot"), "hi all");
    await r.user.click(screen.getByRole("button", { name: "Send" }));
    await waitFor(() => expect(r.db.bot.said).toEqual([["twitch", "hi all"], ["kick", "hi all"]]));
    await r.user.selectOptions(screen.getByLabelText("Send to"), "kick");
    await r.user.type(screen.getByLabelText("Message to send as the bot"), "kick only");
    await r.user.click(screen.getByRole("button", { name: "Send" }));
    await waitFor(() => expect(r.db.bot.said.at(-1)).toEqual(["kick", "kick only"]));
  });
});

describe("commands", () => {
  it("adds a command, tries it without Twitch, and edits it", async () => {
    const { user, db } = await openBot("Commands");
    await user.click(screen.getByRole("button", { name: "Add command" }));
    const dialog = within(screen.getByRole("dialog", { name: "Add command" }));
    await user.type(dialog.getByLabelText("Command"), "!Discord");
    await user.type(dialog.getByLabelText("Response"), "Join us {{user}");
    await user.click(dialog.getByRole("button", { name: "Save" }));
    const table = within(await screen.findByRole("table", { name: "Commands" }));
    expect(table.getByText("!discord")).toBeInTheDocument();
    expect(db.bot.commands[0]).toMatchObject({ name: "discord", permission: "everyone", enabled: true });

    await user.click(screen.getByRole("tab", { name: "Chat & connection" }));
    await user.type(screen.getByLabelText("Test message"), "!discord");
    await user.click(screen.getByRole("button", { name: "Try" }));
    const log = within(screen.getByRole("log", { name: "Chat activity" }));
    expect(await log.findByText(/Join us Test everyone\s+\(test, not sent\)/)).toBeInTheDocument();

    await user.click(screen.getByRole("tab", { name: "Commands" }));
    await user.click(screen.getByRole("button", { name: "Edit !discord" }));
    const edit = within(screen.getByRole("dialog", { name: "Edit !discord" }));
    await user.selectOptions(edit.getByLabelText("Who can use it"), "moderator");
    await user.click(edit.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(db.bot.commands[0].permission).toBe("moderator"));
    await user.click(screen.getByRole("checkbox", { name: "Enable !discord" }));
    await waitFor(() => expect(db.bot.commands[0].enabled).toBe(false));
    await user.click(screen.getByRole("button", { name: "Delete !discord" }));
    await waitFor(() => expect(db.bot.commands).toHaveLength(0));
  });

  it("shows name clashes and Pro-only cooldown fields", async () => {
    const r = renderApp({ engineReady: true });
    r.db.bot.commands.push({ id: "c1", name: "socials", aliases: ["links"], response: "x", permission: "everyone", globalCooldown: 5, userCooldown: 15, cooldownPerPlatform: false, enabled: true, uses: 0 });
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    await r.user.click(within(screen.getAllByRole("radiogroup", { name: "Interface mode" })[0]).getByRole("radio", { name: "Pro" }));
    await r.user.click(nav().getByRole("button", { name: /Bot & Commands/ }));
    await r.user.click(await screen.findByRole("tab", { name: "Commands" }));
    await r.user.click(screen.getByRole("button", { name: "Add command" }));
    const dialog = within(screen.getByRole("dialog", { name: "Add command" }));
    expect(dialog.getByLabelText("Cooldown per viewer (s)")).toHaveValue(15);
    await r.user.type(dialog.getByLabelText("Command"), "links");
    await r.user.type(dialog.getByLabelText("Response"), "y");
    await r.user.click(dialog.getByRole("button", { name: "Save" }));
    expect(await dialog.findByText("!links is already used by !socials.")).toBeInTheDocument();
    await r.user.clear(dialog.getByLabelText("Command"));
    await r.user.type(dialog.getByLabelText("Command"), "discord");
    expect(dialog.getByText("One cooldown across all connected chats.", { exact: false })).toBeInTheDocument();
    await r.user.click(dialog.getByRole("switch", { name: "Separate cooldown on each platform" }));
    expect(dialog.getByText(/the cooldown counts on each platform/)).toBeInTheDocument();
    await r.user.click(dialog.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(r.db.bot.commands.find((c) => c.name === "discord")?.cooldownPerPlatform).toBe(true));
  });
});

describe("timers, moderation, loyalty, giveaways", () => {
  it("adds a timer", async () => {
    const { user, db } = await openBot("Timers");
    await user.click(screen.getByRole("button", { name: "Add timer" }));
    const d = within(screen.getByRole("dialog", { name: "Add timer" }));
    await user.type(d.getByLabelText("Name"), "Socials");
    await user.type(d.getByLabelText("Message"), "Follow me!");
    await user.click(d.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("listitem", { name: "Socials" })).toHaveTextContent("Every 15 min · after 5 chat messages · only while live");
    expect(db.bot.timers).toHaveLength(1);
  });

  it("saves moderation filters", async () => {
    const { user, db } = await openBot("Moderation");
    const links = within(screen.getByRole("region", { name: "Links" }));
    await user.click(links.getByRole("switch", { name: "Links" }));
    await user.selectOptions(screen.getByLabelText("Then", { selector: "#links-action" }), "timeout:600");
    const words = within(screen.getByRole("region", { name: "Blocked words" }));
    await user.click(words.getByRole("switch", { name: "Blocked words" }));
    await user.type(screen.getByLabelText("Blocked words and phrases"), "scam{enter}free followers");
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("Moderation saved.")).toBeInTheDocument();
    expect(db.bot.moderation.links).toMatchObject({ enabled: true, action: { kind: "timeout", seconds: 600 } });
    expect(db.bot.moderation.blockedTerms).toEqual(["scam", "free followers"]);
  });

  it("configures loyalty and edits a balance", async () => {
    const r = renderApp({ engineReady: true });
    r.db.bot.points.push({ platform: "twitch", userId: "1", login: "ana", displayName: "Ana", points: 120 }, { platform: "twitch", userId: "2", login: "bo", displayName: "Bo", points: 300 });
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    await r.user.click(nav().getByRole("button", { name: /Bot & Commands/ }));
    await r.user.click(await screen.findByRole("tab", { name: "Loyalty" }));
    const board = within(await screen.findByRole("list", { name: "Leaderboard" }));
    expect(board.getAllByRole("listitem")[0]).toHaveTextContent("Bo");
    await r.user.click(screen.getByRole("switch", { name: "Award points" }));
    await r.user.clear(screen.getByLabelText("Name"));
    await r.user.type(screen.getByLabelText("Name"), "gems");
    await r.user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(r.db.bot.loyalty).toMatchObject({ enabled: true, pointsName: "gems" }));
    await r.user.click(board.getByRole("button", { name: "Change Ana's points" }));
    const d = within(screen.getByRole("dialog", { name: "Points for Ana" }));
    await r.user.clear(d.getByLabelText("Points"));
    await r.user.type(d.getByLabelText("Points"), "500");
    await r.user.click(d.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(r.db.bot.points.find((p) => p.login === "ana")!.points).toBe(500));
    await r.user.click(screen.getByRole("button", { name: "Reset all" }));
    await r.user.click(within(screen.getByRole("dialog", { name: "Reset all points?" })).getByRole("button", { name: "Reset" }));
    await waitFor(() => expect(r.db.bot.points).toHaveLength(0));
  });

  it("runs a giveaway: open, entries, close, draw", async () => {
    const { user, db } = await openBot("Giveaways");
    await user.type(screen.getByLabelText("Prize"), "Game key");
    await user.click(screen.getByRole("button", { name: "Open giveaway" }));
    await waitFor(() => expect(db.bot.giveaways[0]?.status).toBe("open"));
    db.bot.giveaways[0].entries.push({ userId: "1", login: "ana", displayName: "Ana", enteredAt: 1, winnerRank: null }, { userId: "2", login: "bo", displayName: "Bo", enteredAt: 2, winnerRank: null });
    expect(await within(await screen.findByRole("list", { name: "Entries" }, { timeout: 3000 })).findByText("Bo")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Open giveaway" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Close entries" }));
    await waitFor(() => expect(db.bot.giveaways[0].status).toBe("closed"));
    await user.click(screen.getByRole("button", { name: "Draw winner" }));
    expect(await within(screen.getByLabelText("Winners")).findByText(/#1 Ana/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Draw winner" }));
    expect(await within(screen.getByLabelText("Winners")).findByText(/#2 Bo/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Draw winner" })).toBeDisabled();
  });
});
