// Problems found by using the program as a new user would.
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import { TextInput } from "../components/ui";
import { renderApp } from "../test/render";

const nav = () => within(screen.getByRole("navigation", { name: "Main" }));

function Box() {
  const [n, setN] = useState(4500);
  return (
    <>
      <TextInput aria-label="Bitrate" type="number" value={n} onChange={(e) => setN(Number(e.target.value))} />
      <output>{n}</output>
    </>
  );
}

describe("number boxes", () => {
  it("can be emptied and typed in again", async () => {
    const user = userEvent.setup();
    render(<Box />);
    const box = screen.getByLabelText<HTMLInputElement>("Bitrate");
    await user.clear(box);
    expect(box.value).toBe("");
    await user.type(box, "2500");
    expect(box.value).toBe("2500");
    expect(screen.getByRole("status")).toHaveTextContent("2500");
    await user.clear(box);
    await user.tab();
    expect(box.value).toBe("0");
  });
});

describe("recordings", () => {
  const entry = (id: string, fileExists: boolean) => ({ id, kind: "recording", path: `/v/${id}.mp4`, container: "fragmentedMp4", width: 1920, height: 1080, fps: "60", startedAt: 1_000, endedAt: 61_000, bytes: 5_000_000, error: null, fileExists });

  it("can be played and shown in their folder, unless the file is gone", async () => {
    const { user, db } = renderApp({ engineReady: true });
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    db.history = [entry("one", true), entry("gone", false)] as typeof db.history;
    await user.click(nav().getByRole("button", { name: "Recordings" }));
    await user.click(await screen.findByRole("button", { name: "Play one.mp4" }));
    await user.click(screen.getByRole("button", { name: "Show one.mp4 in its folder" }));
    expect(db.opened).toEqual(["play one", "folder one"]);
    expect(screen.queryByRole("button", { name: "Play gone.mp4" })).toBeNull();
    db.history[0].fileExists = false;
    await user.click(screen.getByRole("button", { name: "Play one.mp4" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("The file isn't there any more");
  });
});

describe("the mixer", () => {
  const studio = async () => {
    const r = renderApp({ engineReady: true });
    await r.user.click(await screen.findByRole("button", { name: "Studio" }));
    await screen.findByRole("region", { name: "Audio mixer" });
    return { ...r, dock: () => within(screen.getByRole("region", { name: "Audio mixer" })), names: () => r.db.mixer.map((c) => c.name) };
  };

  it("takes channels from a list, for every scene, without making them sources", async () => {
    const { user, db, dock, names } = await studio();
    db.outputs = ["Game (Wave Link)", "Music (Wave Link)", "Voice Chat (Wave Link)"];
    db.mixer = [];
    const sources = JSON.stringify(db.collections);
    await user.click(dock().getByRole("button", { name: "Add sound" }));
    const item = (name: RegExp) => screen.findByRole("menuitemcheckbox", { name });
    for (const name of [/Game/, /Music/, /Voice Chat/]) {
      await user.click(await item(name));
      await waitFor(async () => expect(await item(name)).toBeChecked());
    }
    // Another click takes it out again.
    await user.click(await item(/Voice Chat/));
    await waitFor(() => expect(names()).toEqual(["Game (Wave Link)", "Music (Wave Link)"]));
    expect(JSON.stringify(db.collections)).toBe(sources);
    expect(within(screen.getByRole("list", { name: "Layers" })).queryByText(/Wave Link/)).toBeNull();

    // Also there in a new scene, and known as "in the mixer" next time.
    await user.click(screen.getByRole("button", { name: "Add scene" }));
    expect(await dock().findByRole("slider", { name: "Game (Wave Link) volume" })).toBeInTheDocument();
    await user.click(dock().getByRole("button", { name: "Add sound" }));
    expect(await item(/Game/)).toBeChecked();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("mutes, removes and puts back a channel with its volume", async () => {
    const { user, db, dock, names } = await studio();
    await user.click(screen.getByRole("button", { name: "Add scene" }));
    await user.click(await dock().findByRole("button", { name: "Add desktop audio" }));
    await user.click(await dock().findByRole("button", { name: "Mute Desktop audio" }));
    await waitFor(() => expect(db.mixer[0].audio.muted).toBe(true));
    await user.click(dock().getByRole("button", { name: "Remove Desktop audio from the mixer" }));
    await waitFor(() => expect(names()).toEqual([]));
    await user.click(await screen.findByRole("button", { name: "Put it back" }));
    await waitFor(() => expect(db.mixer.map((c) => c.audio.muted)).toEqual([true]));
  });

  it("opens the name, device and filters of a channel", async () => {
    const { user, db, dock } = await studio();
    await user.click(screen.getByRole("button", { name: "Add scene" }));
    await user.click(await dock().findByRole("button", { name: "Add microphone" }));
    await user.click(await dock().findByRole("button", { name: "Microphone" }));
    const panel = within(screen.getByRole("region", { name: "Properties" }));
    const name = panel.getByLabelText("Name");
    await user.clear(name);
    await user.type(name, "My voice{Enter}");
    await waitFor(() => expect(db.mixer[0].name).toBe("My voice"));
    expect(panel.queryByText("Fit to canvas")).toBeNull();
  });

  it("shows sound once when it's in the mixer and in the scene, and says so", async () => {
    const { user, dock, names } = await studio();
    await user.click(dock().getByRole("button", { name: "Add sound" }));
    await user.click(await screen.findByRole("menuitemcheckbox", { name: /^Standard microphone/ }));
    await waitFor(() => expect(names()).toEqual(["Microphone"]));
    expect(dock().getAllByRole("slider")).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: "Add source" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Microphone" }));
    await user.click(await within(screen.getByRole("dialog")).findByRole("button", { name: "Add" }));
    expect(await screen.findByText(/You hear it once/)).toBeInTheDocument();
  });

  it("is also on the Audio page", async () => {
    const { user, db } = renderApp({ engineReady: true });
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    db.outputs = ["Music (Wave Link)"];
    await user.click(nav().getByRole("button", { name: "Audio" }));
    await user.click(await screen.findByRole("button", { name: "Add sound" }));
    await user.click(await screen.findByRole("menuitemcheckbox", { name: /Music/ }));
    await user.click(await screen.findByRole("button", { name: "Remove Music (Wave Link) from the mixer" }));
    await waitFor(() => expect(db.mixer).toEqual([]));
  });
});

describe("overlay editor", () => {
  async function editor() {
    const r = renderApp({ engineReady: true });
    await r.user.click(await screen.findByRole("button", { name: "Overlays" }));
    await r.user.click((await screen.findAllByRole("button", { name: "New overlay" }))[0]);
    await r.user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Create" }));
    await screen.findByRole("button", { name: "Add widget" });
    return r;
  }

  it("undoes with the keyboard wherever you clicked last", async () => {
    const { user } = await editor();
    await user.click(screen.getByRole("button", { name: "Add widget" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: /^Text/ }));
    await user.click(screen.getByRole("button", { name: "Test alert" }));
    expect(screen.getByRole("button", { name: "Hide Text" })).toBeInTheDocument();
    await user.keyboard("{Control>}z{/Control}");
    expect(screen.queryByRole("button", { name: "Hide Text" })).toBeNull();
    // Once, not twice, with the canvas in focus.
    await user.keyboard("{Control>}{Shift>}z{/Shift}{/Control}");
    screen.getByRole("application", { name: "Overlay canvas" }).focus();
    await user.keyboard("{Delete}");
    expect(screen.queryByRole("button", { name: "Hide Text" })).toBeNull();
  });

  it("keeps a change made just before you leave the page", async () => {
    const { user, db } = await editor();
    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Renamed" } });
    await user.click(nav().getByRole("button", { name: "Studio" }));
    await waitFor(() => expect(db.overlays.list[0].name).toBe("Renamed"));
  });
});

describe("the sound check before going live", () => {
  const ready = async (change: (db: ReturnType<typeof renderApp>["db"]) => void) => {
    localStorage.clear();
    const r = renderApp({ engineReady: true });
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    await r.user.click(nav().getByRole("button", { name: "Destinations" }));
    await r.user.click(await screen.findByRole("button", { name: "Add destination" }));
    const dlg = within(screen.getByRole("dialog"));
    await r.user.type(dlg.getByLabelText("Stream key"), "key");
    await r.user.click(dlg.getByRole("button", { name: "Add destination" }));
    change(r.db);
    const go = async () => r.user.click(await within(screen.getByRole("banner")).findByRole("button", { name: "Go Live" }));
    return { ...r, go, scene: () => r.db.collections[0].scenes[0] };
  };

  it("goes live at once when the microphone hears something", async () => {
    const { db, go } = await ready(() => {});
    await go();
    await waitFor(() => expect(db.live.size).toBe(1));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("stops for a silent microphone, and notices when it works", async () => {
    const { user, db, go } = await ready((d) => (d.silent = true));
    await go();
    expect(await screen.findByText("Your microphone hears nothing", undefined, { timeout: 4000 })).toBeInTheDocument();
    expect(db.live.size).toBe(0);
    db.silent = false;
    expect(await screen.findByText("Your microphone works")).toBeInTheDocument();
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Go live" }));
    await waitFor(() => expect(db.live.size).toBe(1));
  });

  it("points out a muted microphone, and can be told not to", async () => {
    const { user, db, go } = await ready((d) => d.collections[0].scenes[0].items.forEach((i) => (i.audio.muted = true)));
    await go();
    expect(await screen.findByText("Your microphone is off")).toBeInTheDocument();
    await user.click(screen.getByLabelText("Don't ask this again"));
    await user.click(screen.getByRole("button", { name: "Go live anyway" }));
    await waitFor(() => expect(db.live.size).toBe(1));
    expect(localStorage.getItem("sound-check-skip-muted")).toBe("1");
  });

  it("points out a stream without sound and leads to the mixer", async () => {
    const { user, db, go } = await ready((d) => (d.collections[0].scenes[0].items = []));
    await go();
    expect(await screen.findByText("Your stream has no sound")).toBeInTheDocument();
    expect(screen.queryByLabelText("Don't ask this again")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Open the mixer" }));
    expect(await screen.findByRole("heading", { name: "Audio", level: 1 })).toBeInTheDocument();
    expect(db.live.size).toBe(0);
  });
});

describe("chat in Studio", () => {
  const studio = async (change?: (db: ReturnType<typeof renderApp>["db"]) => void) => {
    localStorage.clear();
    const r = renderApp({ engineReady: true });
    change?.(r.db);
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    await r.user.click(nav().getByRole("button", { name: "Studio" }));
    await screen.findByRole("heading", { name: "Studio", level: 1 });
    return r;
  };

  it("leads to connecting a chat when there's none", async () => {
    const { user } = await studio();
    expect(screen.queryByRole("region", { name: "Chat" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Show chat" }));
    await user.click(await within(screen.getByRole("region", { name: "Chat" })).findByRole("button", { name: "Connect a chat" }));
    expect(await screen.findByRole("heading", { name: "Bot & Commands", level: 1 })).toBeInTheDocument();
  });

  it("shows messages, sends one, and stays open next time", async () => {
    const { user, db } = await studio((d) => {
      d.bot.platforms.twitch.chatState = { state: "joined", readOnly: false };
      d.bot.log.push({ seq: 1, at: Date.now(), kind: "chat", platform: "twitch", user: "Pixie", role: "everyone", text: "hello there" });
    });
    await user.click(screen.getByRole("button", { name: "Show chat" }));
    const chat = within(screen.getByRole("region", { name: "Chat" }));
    expect(await chat.findByText("hello there")).toBeInTheDocument();
    await user.type(chat.getByLabelText("Message to every chat"), "welcome{Enter}");
    await waitFor(() => expect(db.bot.said).toContainEqual(["twitch", "welcome"]));
    expect(localStorage.getItem("studio-chat-open")).toBe("1");
    // Properties come along once there's something to change.
    expect(screen.queryByRole("region", { name: "Properties" })).toBeNull();
    await user.click(within(screen.getByRole("region", { name: "Sources" })).getAllByText(/capture|Microphone|audio/i)[0]);
    expect(await screen.findByRole("region", { name: "Properties" })).toBeInTheDocument();
  });

  const TWITCH = { platform: "twitch" as const, name: "Twitch", title: "Old", category: { id: "1", name: "Just Chatting" }, hasCategories: true, problem: null };
  const YOUTUBE = { platform: "youtube" as const, name: "YouTube", title: "Old", category: null, hasCategories: false, problem: null };
  const openInfo = async (user: ReturnType<typeof renderApp>["user"]) => {
    await user.click(screen.getByRole("button", { name: "Title & category" }));
    return within(await screen.findByRole("dialog", { name: "Title & category" }));
  };

  it("changes the title everywhere and the category where there is one", async () => {
    const { user, db } = await studio((d) => (d.streamInfo = [TWITCH, YOUTUBE]));
    const dlg = await openInfo(user);
    const title = await dlg.findByLabelText("Title");
    expect(title).toHaveValue("Old");
    expect(dlg.getByRole("button", { name: "Save" })).toBeDisabled();
    await user.clear(title);
    await user.type(title, "New stream");
    await user.type(dlg.getByLabelText("Category on Twitch"), "rus");
    await user.click(await dlg.findByRole("button", { name: "Rust" }));
    expect(dlg.queryByLabelText("Category on YouTube")).toBeNull();
    await user.click(dlg.getByRole("button", { name: "Save" }));
    expect(await dlg.findByText("Saved.")).toBeInTheDocument();
    expect(db.streamInfoSet).toEqual([["twitch", "New stream", "2"], ["youtube", "New stream", null]]);
  });

  it("only sends what changed, and one that fails doesn't stop the other", async () => {
    const { user, db } = await studio((d) => (d.streamInfo = [YOUTUBE, { ...TWITCH, title: "Different" }]));
    const dlg = await openInfo(user);
    expect(await dlg.findByText(/different titles now/)).toBeInTheDocument();
    await user.type(dlg.getByLabelText("Category on Twitch"), "rust");
    await user.click(await dlg.findByRole("button", { name: "Rust" }));
    await user.click(dlg.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(db.streamInfoSet).toEqual([["twitch", null, "2"]]));
    fireEvent.change(dlg.getByLabelText("Title"), { target: { value: "x".repeat(120) } });
    await user.click(dlg.getByRole("button", { name: "Save" }));
    expect(await dlg.findByText(/YouTube takes titles up to 100/)).toBeInTheDocument();
    expect(db.streamInfoSet.at(-1)).toEqual(["twitch", "x".repeat(120), null]);
  });

  it("says why it can't, and where to go", async () => {
    const { user } = await studio((d) => (d.streamInfo = [{ ...TWITCH, title: "", problem: "Sign in to Twitch again." }]));
    const dlg = await openInfo(user);
    expect(await dlg.findByText("Sign in to Twitch again.")).toBeInTheDocument();
    expect(dlg.queryByLabelText("Title")).toBeNull();
    await user.click(dlg.getByRole("button", { name: "Open Bot & Commands" }));
    expect(await screen.findByRole("heading", { name: "Bot & Commands", level: 1 })).toBeInTheDocument();
  });

  it("adds a web page, with its sound in the mixer, and changes it", async () => {
    const { user, db } = await studio();
    await user.click(screen.getByRole("button", { name: "Add source" }));
    await user.click(await screen.findByRole("button", { name: "Web page" }));
    const dlg = within(screen.getByRole("dialog"));
    await user.click(dlg.getByRole("button", { name: "Add" }));
    expect(await dlg.findByText("Paste the address of the page.")).toBeInTheDocument();
    await user.click(dlg.getByLabelText("Address of the page"));
    await user.paste("  streamelements.com/overlay/abc/def ");
    await user.click(dlg.getByRole("button", { name: "Add" }));
    const page = () => db.collections[0].scenes[0].items.find((i) => i.source.kind === "browser");
    await waitFor(() => expect(page()).toMatchObject({ name: "streamelements.com", source: { url: "https://streamelements.com/overlay/abc/def", width: 800, height: 600, css: "", closeWhenHidden: false } }));
    expect(await within(screen.getByRole("region", { name: "Audio mixer" })).findByText("streamelements.com")).toBeInTheDocument();
    const props = within(await screen.findByRole("region", { name: "Properties" }));
    fireEvent.change(await props.findByLabelText("Width"), { target: { value: "1920" } });
    await user.click(props.getByRole("button", { name: "Apply" }));
    await waitFor(() => expect(page()?.source).toMatchObject({ width: 1920, height: 600 }));
  });
});
