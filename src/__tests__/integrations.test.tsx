import { act, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { MemoryBackendOptions } from "../test/memoryBackend";
import { renderApp } from "../test/render";

const nav = () => within(screen.getByRole("navigation", { name: "Main" }));
const list = () => within(screen.getByRole("navigation", { name: "Integrations" }));

async function open(section: RegExp, heading: string, opts: MemoryBackendOptions = {}) {
  const r = renderApp({ engineReady: true, ...opts });
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  await r.user.click(nav().getByRole("button", { name: section }));
  await screen.findByRole("heading", { name: heading, level: 1 });
  return r;
}

async function newWorkflow(r: Awaited<ReturnType<typeof open>>, template: RegExp) {
  await r.user.click(screen.getByRole("button", { name: "New workflow" }));
  const dlg = within(await screen.findByRole("dialog", { name: "New workflow" }));
  await r.user.click(dlg.getByRole("radio", { name: template }));
  await r.user.click(dlg.getByRole("button", { name: "Create" }));
  await screen.findByLabelText("Trigger");
}

describe("integrations", () => {
  it("connects a service with a key that is never shown again", async () => {
    const r = await open(/Integrations/, "Integrations");
    await r.user.click(list().getByRole("button", { name: /Streamlabs/ }));
    const status = () => screen.getByRole("status", { name: "Connection status" });
    expect(status()).toHaveTextContent("Off");
    await r.user.click(screen.getByRole("switch", { name: "On" }));
    await waitFor(() => expect(status()).toHaveTextContent("Socket API token is missing."));

    await r.user.type(screen.getByLabelText("Socket API token"), "abc123");
    await r.user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(r.db.integrations.secrets["streamlabs/token"]).toBe("abc123"));
    expect(screen.getByLabelText("Socket API token")).toHaveValue("");
    expect(document.body.innerHTML).not.toContain("abc123");
    await r.user.click(screen.getByRole("button", { name: "Send a test tip" }));
    await screen.findByText("Sent.");
    expect(r.db.integrations.tests).toEqual(["streamlabs"]);

    await r.user.click(screen.getByRole("button", { name: "Remove" }));
    await r.user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(r.db.integrations.secrets).toEqual({}));
  });

  it("keeps what was typed when a setting is refused", async () => {
    const r = await open(/Integrations/, "Integrations");
    await r.user.click(list().getByRole("button", { name: /Streamer\.bot/ }));
    const port = screen.getByLabelText("Port");
    await r.user.clear(port);
    await r.user.type(port, "99999");
    await r.user.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("Port: enter a port from 1 to 65535.")).toBeInTheDocument();
    expect(port).toHaveValue("99999");
  });

  it("signs in through the browser", async () => {
    const r = await open(/Integrations/, "Integrations");
    await r.user.click(list().getByRole("button", { name: /Crowd Control/ }));
    await r.user.click(screen.getByRole("button", { name: "Sign in with Crowd Control" }));
    expect(await screen.findByText("Enter the Application ID first.")).toBeInTheDocument();
    await r.user.type(screen.getByLabelText("Application ID"), "ccaid-1");
    await r.user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(r.db.integrations.services[2].options.appId).toBe("ccaid-1"));
    await r.user.click(screen.getByRole("button", { name: "Sign in with Crowd Control" }));
    expect(await screen.findByText("AB-12")).toBeInTheDocument();
    expect(r.db.bot.opened).toEqual(["https://example.com/approve"]);

    // Approved: the backend says so, and the page follows.
    act(() => {
      const s = r.db.integrations.services[2];
      Object.assign(s, { signIn: null, enabled: true, secretsSet: ["token"], status: { state: "connected", detail: "Ana" } });
      r.db.integrations.recent.push({ kind: "crowdControl", platform: "crowdControl", user: "Bo", amount: "Spawn Creeper", message: "", atMs: 1 });
      r.db.integrations.listeners.forEach((f) => f());
    });
    expect(await screen.findByText("Connected: Ana")).toBeInTheDocument();
    expect(screen.getByRole("list", { name: "Recent events" })).toHaveTextContent("Bo sent Spawn Creeper");
    expect(screen.getByRole("button", { name: "Sign out" })).toBeInTheDocument();
  });

  it("asks before a Stream Deck may connect, from any page", async () => {
    const r = await open(/Audio/, "Audio");
    act(() => {
      r.db.streamDeck.pairing = { id: "deck-1", name: "Stream Deck", code: "4821" };
      r.db.streamDeck.listeners.forEach((f) => f());
    });
    const dlg = within(await screen.findByRole("dialog", { name: "Let a Stream Deck control Rogue Studio?" }));
    expect(dlg.getByText("4821")).toBeInTheDocument();
    await r.user.click(dlg.getByRole("button", { name: "Allow" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await r.user.click(nav().getByRole("button", { name: /Integrations/ }));
    const devices = await screen.findByRole("list", { name: "Allowed devices" });
    expect(devices).toHaveTextContent("Stream DeckConnected");
    await r.user.click(screen.getByRole("button", { name: "Install the plugin again" }));
    await screen.findByText("Continue in the Stream Deck app.");
    expect(r.db.streamDeck.installs).toBe(1);
    await r.user.click(within(devices).getByRole("button", { name: "Remove" }));
    expect(await screen.findByText("None yet.")).toBeInTheDocument();
  });
});

describe("integration steps in automation", () => {
  it("builds a heart-rate workflow with a sound", async () => {
    const r = await open(/Automation/, "Automation");
    await newWorkflow(r, /Heart rate too high/);
    expect(screen.getByRole("radio", { name: "Reaches or passes" })).toBeChecked();
    const bpm = screen.getByLabelText("Beats per minute");
    await r.user.clear(bpm);
    await r.user.type(bpm, "150");
    await r.user.selectOptions(screen.getByLabelText("Add step"), "Play a sound");
    r.db.overlays.nextPick = "/sounds/horn.mp3";
    await r.user.click(screen.getByRole("button", { name: "Choose a sound file" }));
    await waitFor(() => expect(screen.getByLabelText("Sound file")).toHaveValue("/sounds/horn.mp3"));
    await r.user.selectOptions(screen.getByLabelText("Add condition"), "Heart rate");
    await r.user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(r.db.automation.workflows[0]).toMatchObject({
        trigger: { type: "heartRate", above: true, bpm: 150 },
        conditions: [{ type: "heartRate", op: "ge", bpm: 120 }],
        actions: [{ type: "sendChat" }, { type: "playSound", path: "/sounds/horn.mp3", volume: 80, output: "auto" }],
      }),
    );
  });

  it("reacts to one Crowd Control effect", async () => {
    const r = await open(/Automation/, "Automation");
    await newWorkflow(r, /Thank tippers/);
    await r.user.selectOptions(screen.getByLabelText("Event"), "Crowd Control effects");
    expect(screen.queryByLabelText("At least (amount)")).not.toBeInTheDocument();
    await r.user.type(screen.getByLabelText("Only the effect"), "creeper");
    await r.user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(r.db.automation.workflows[0].trigger).toEqual({ type: "activity", kind: "crowdControl", minAmount: 0, contains: "creeper" }));
  });

  it("picks Streamer.bot actions and keeps a saved choice while it is closed", async () => {
    const r = await open(/Automation/, "Automation");
    await newWorkflow(r, /Blank/);
    r.db.integrations.catalogs.streamerBot = { actions: [{ id: "g1", name: "Hype", group: "Alerts", enabled: true }] };
    await r.user.selectOptions(screen.getByLabelText("Add step"), "Run a Streamer.bot action");
    await screen.findByRole("option", { name: "Alerts › Hype" });
    await r.user.selectOptions(screen.getByLabelText("Action"), "Alerts › Hype");
    await r.user.click(screen.getByRole("button", { name: "+ Argument" }));
    await r.user.type(screen.getByLabelText("Argument 1 name"), "who");
    await r.user.type(screen.getByLabelText("Argument 1 value"), "{{user}");
    await r.user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(r.db.automation.workflows[0].actions[1]).toEqual({ type: "streamerBotAction", actionId: "g1", name: "Hype", args: { who: "{user}" } }));

    delete r.db.integrations.catalogs.streamerBot;
    await r.user.click(await screen.findByRole("button", { name: "Reload the action list" }));
    expect(await screen.findByText(/Streamer\.bot is turned off/)).toBeInTheDocument();
    expect(screen.getByLabelText("Action")).toHaveValue("g1");
    await r.user.click(screen.getByRole("button", { name: "Set up Streamer.bot" }));
    await screen.findByRole("heading", { name: "Integrations", level: 1 });
  });
});
