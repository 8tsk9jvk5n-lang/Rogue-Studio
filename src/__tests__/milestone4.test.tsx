import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { Destination } from "../lib/types";
import { renderApp } from "../test/render";

const nav = () => within(screen.getByRole("navigation", { name: "Main" }));

function dest(id: string, name: string, over: Partial<Destination> = {}): Destination {
  return {
    id, name, platform: "twitch", serverUrl: "rtmp://live.twitch.tv/app", enabled: true, videoBitrateKbps: 6000, audioBitrateKbps: 160,
    keyframeSec: 2, videoEncoder: null, reconnectRetries: 20, reconnectDelaySec: 2, hasKey: true, ...over,
  };
}

async function setup(destinations: Destination[] = [], section?: RegExp) {
  const r = renderApp({ engineReady: true });
  for (const d of destinations) {
    r.db.destinations.push(d);
    if (d.hasKey) r.db.keys.set(d.id, `key-${d.id}`);
  }
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  if (section) await r.user.click(nav().getByRole("button", { name: section }));
  return r;
}

describe("destinations", () => {
  it("adds a destination; the key goes to the keychain and is never shown again", async () => {
    const { user, db } = await setup([], /Destinations/);
    await user.click(await screen.findByRole("button", { name: "Add your first destination" }));
    const dialog = within(screen.getByRole("dialog", { name: "Add destination" }));
    await user.selectOptions(dialog.getByLabelText("Platform"), "youtube");
    expect(dialog.getByLabelText("Name")).toHaveValue("YouTube Live");
    const key = dialog.getByLabelText("Stream key");
    expect(key).toHaveAttribute("type", "password");
    await user.type(key, "abcd-efgh-1234");
    await user.click(dialog.getByRole("button", { name: "Add destination" }));
    const item = within(await screen.findByRole("listitem", { name: "YouTube Live" }));
    expect(item.getByText("Key saved securely")).toBeInTheDocument();
    expect([...db.keys.values()]).toEqual(["abcd-efgh-1234"]);
    expect(JSON.stringify(db.destinations)).not.toContain("abcd-efgh");
    expect(db.destinations[0].serverUrl).toBe("rtmps://a.rtmps.youtube.com:443/live2");
    expect(document.body.textContent).not.toContain("abcd-efgh-1234");

    // Editing without a new key keeps the saved one.
    await user.click(item.getByRole("button", { name: "Edit" }));
    const edit = within(screen.getByRole("dialog", { name: "Edit YouTube Live" }));
    expect(edit.getByLabelText("Stream key")).toHaveValue("");
    expect(edit.getByLabelText("Stream key")).toHaveAttribute("placeholder", expect.stringMatching(/Saved/));
    await user.clear(edit.getByLabelText("Video bitrate (kbps)"));
    await user.type(edit.getByLabelText("Video bitrate (kbps)"), "8000");
    await user.click(edit.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(db.destinations[0].videoBitrateKbps).toBe(8000));
    expect([...db.keys.values()]).toEqual(["abcd-efgh-1234"]);
  });

  it("shows validation errors from the backend in the dialog", async () => {
    const { user } = await setup([], /Destinations/);
    await user.click(await screen.findByRole("button", { name: "Add destination" }));
    const dialog = within(screen.getByRole("dialog", { name: "Add destination" }));
    await user.selectOptions(dialog.getByLabelText("Platform"), "custom");
    await user.type(dialog.getByLabelText("Server URL"), "http://example.com");
    await user.type(dialog.getByLabelText("Stream key"), "k");
    await user.click(dialog.getByRole("button", { name: "Add destination" }));
    expect(await dialog.findByText(/must start with/)).toBeInTheDocument();
  });

  it("removes a destination after confirmation", async () => {
    const { user, db } = await setup([dest("d1", "Twitch")], /Destinations/);
    await user.click(within(await screen.findByRole("listitem", { name: "Twitch" })).getByRole("button", { name: "Remove" }));
    await user.click(within(screen.getByRole("dialog", { name: "Remove destination?" })).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(db.destinations).toHaveLength(0));
    expect(db.keys.size).toBe(0);
  });
});

describe("going live", () => {
  it("brings you to Destinations until one is switched on", async () => {
    const { user } = await setup([dest("d1", "Twitch", { enabled: false })]);
    const live = await screen.findByRole("button", { name: "Set up streaming" });
    expect(live).toHaveAccessibleDescription(/Switch on at least one/);
    expect(screen.queryByRole("button", { name: /Go Live/ })).toBeNull();
    await user.click(live);
    expect(await screen.findByRole("heading", { name: "Destinations", level: 1 })).toBeInTheDocument();
  });

  it("goes live on every enabled destination, reports health, and ends after confirmation", async () => {
    const { user, db } = await setup([
      dest("d1", "Twitch"),
      dest("d2", "Kick", { platform: "kick", serverUrl: "rtmps://kick.example/app" }),
      dest("d3", "Backup", { platform: "custom", serverUrl: "rtmp://down.example/live", videoBitrateKbps: 3000 }),
      dest("d4", "YouTube", { platform: "youtube", enabled: false }),
    ]);
    await user.click(screen.getByRole("button", { name: /Go Live/ }));
    await waitFor(() => expect([...db.live.keys()]).toEqual(["d1", "d2", "d3"]));
    const end = await screen.findByRole("button", { name: "End stream" }, { timeout: 3000 });
    expect(end).toHaveTextContent(/LIVE \d:\d\d/);

    await user.click(nav().getByRole("button", { name: /Destinations/ }));
    const twitch = within(await screen.findByRole("listitem", { name: "Twitch" }));
    await waitFor(() => expect(twitch.getByText("● Live")).toBeInTheDocument(), { timeout: 3000 });
    expect(twitch.getByText("Shared encoder")).toBeInTheDocument();
    expect(twitch.getByText(/5,820 kbps/)).toBeInTheDocument();
    const backup = within(screen.getByRole("listitem", { name: "Backup" }));
    expect(backup.getByText(/Could not connect to the server/)).toBeInTheDocument();
    expect(backup.queryByText("Shared encoder")).not.toBeInTheDocument();
    expect(within(screen.getByRole("listitem", { name: "YouTube" })).getByRole("button", { name: "Add to stream" })).toBeEnabled();

    // The top bar says so too, on every page.
    expect(screen.getByRole("button", { name: "End stream" })).toHaveTextContent("2/3");
    expect(screen.getByRole("alert")).toHaveTextContent(/Backup: Could not connect/);

    // Stop one; the other keeps going.
    await user.click(within(screen.getByRole("listitem", { name: "Kick" })).getByRole("button", { name: "Stop this one" }));
    await waitFor(() => expect(db.live.has("d2")).toBe(false));
    expect(db.live.has("d1")).toBe(true);

    await user.click(screen.getByRole("button", { name: "End stream" }));
    const confirm = within(screen.getByRole("dialog", { name: "End the stream?" }));
    expect(confirm.getByText(/Twitch/)).toBeInTheDocument();
    await user.click(confirm.getByRole("button", { name: "End stream" }));
    await waitFor(() => expect(db.live.size).toBe(0));
    expect(await screen.findByRole("button", { name: /Go Live/ })).toBeEnabled();
  });

  it("reports why nothing went live", async () => {
    const { user } = await setup([dest("d1", "Twitch", { hasKey: false })]);
    await user.click(screen.getByRole("button", { name: /Go Live/ }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/no stream key/);
  });
});

describe("analytics", () => {
  it("lists past streams with measured totals", async () => {
    const r = renderApp({ engineReady: true });
    r.db.sessions.push({
      id: "s1", startedAt: 1_700_000_000_000, endedAt: 1_700_000_060_000,
      outputs: [
        { id: "o1", destinationId: "d1", name: "Twitch", platform: "twitch", startedAt: 1_700_000_000_000, endedAt: 1_700_000_060_000, bytes: 45_000_000, frames: 1800, droppedFrames: 36, reconnects: 1, error: null },
        { id: "o2", destinationId: "d2", name: "Kick", platform: "kick", startedAt: 1_700_000_000_000, endedAt: 1_700_000_005_000, bytes: 0, frames: 0, droppedFrames: 0, reconnects: 0, error: "The server rejected the stream. Check your stream key." },
      ],
    });
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    await r.user.click(nav().getByRole("button", { name: /Analytics/ }));
    const list = within(await screen.findByRole("list", { name: "Stream history" }));
    expect(list.getByText("1:00 · 2 destinations")).toBeInTheDocument();
    expect(list.getByText("6,000 kbps")).toBeInTheDocument(); // 45 MB over 60 s
    expect(list.getByText("36 (2.0%)")).toBeInTheDocument();
    expect(list.getByText(/rejected the stream/)).toBeInTheDocument();
    expect(screen.getByText(/For viewers and followers, look at the dashboard/)).toBeInTheDocument();
    await r.user.click(list.getByRole("button", { name: "Delete this entry" }));
    await waitFor(() => expect(r.db.sessions).toHaveLength(0));
  });
});
