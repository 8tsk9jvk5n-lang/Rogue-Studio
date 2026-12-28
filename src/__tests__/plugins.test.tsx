import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { pluginManifest, type MemoryBackendOptions } from "../test/memoryBackend";
import { renderApp } from "../test/render";

const nav = () => within(screen.getByRole("navigation", { name: "Main" }));

async function open(section: RegExp, heading: string, opts: MemoryBackendOptions = {}) {
  const r = renderApp({ engineReady: true, ...opts });
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  await r.user.click(nav().getByRole("button", { name: section }));
  await screen.findByRole("heading", { name: heading, level: 1 });
  return r;
}

async function installExample(r: Awaited<ReturnType<typeof open>>, name: string) {
  await r.user.click(await screen.findByRole("button", { name: `Install ${name}` }));
  const dlg = within(await screen.findByRole("dialog", { name: `Install ${name}?` }));
  await r.user.click(dlg.getByRole("button", { name: "Install and allow" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
}

describe("plugins", () => {
  it("installs an example after showing its permissions, then manages it", async () => {
    const r = await open(/Plugins/, "Plugins");
    expect(screen.getByText("No plugins yet. Try an example below.")).toBeInTheDocument();
    await r.user.click(screen.getByRole("button", { name: "Install Dice roller" }));
    const dlg = within(await screen.findByRole("dialog", { name: "Install Dice roller?" }));
    const perms = dlg.getByRole("list", { name: "Permissions" });
    expect(perms).toHaveTextContent("Read chat messages from your connected chats");
    expect(perms).toHaveTextContent("Send chat messages as you (or your bot)");
    expect(dlg.getByText("Only install plugins from people you trust")).toBeInTheDocument();
    await r.user.click(dlg.getByRole("button", { name: "Install and allow" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    expect(r.db.plugins.installed.map((p) => p.manifest.id)).toEqual(["app.roguestudio.dice"]);
    expect(screen.getByRole("heading", { name: "Dice roller", level: 2 })).toBeInTheDocument();
    expect(screen.getByRole("status", { name: "Plugin status" })).toHaveTextContent("Running");
    expect(screen.getByText("Roll dice")).toBeInTheDocument();
    expect(screen.getByText("Someone rolled a natural 20")).toBeInTheDocument();
    expect(await screen.findByRole("list", { name: "Plugin log" })).toHaveTextContent("Installed Dice roller 1.0.0.");
    expect(screen.getByRole("button", { name: "Reinstall Dice roller" })).toBeInTheDocument();

    // Settings.
    const cmd = screen.getByLabelText("Chat command");
    await r.user.clear(cmd);
    await r.user.type(cmd, "dice");
    await r.user.click(screen.getByRole("button", { name: "Save settings" }));
    await waitFor(() => expect(r.db.plugins.installed[0].settings.command).toBe("dice"));

    // Off and on.
    await r.user.click(screen.getByRole("switch", { name: "On" }));
    await waitFor(() => expect(r.db.plugins.installed[0].enabled).toBe(false));
    expect(screen.getByRole("status", { name: "Plugin status" })).toHaveTextContent("Off");

    // Uninstall asks first.
    await r.user.click(screen.getByRole("button", { name: "Uninstall" }));
    const confirm = within(await screen.findByRole("dialog", { name: "Uninstall Dice roller?" }));
    await r.user.click(confirm.getByRole("button", { name: "Uninstall" }));
    await waitFor(() => expect(r.db.plugins.installed).toEqual([]));
  });

  it("installs from a file and highlights new permissions in an update", async () => {
    const v1 = pluginManifest({ id: "com.friend.counter", name: "Counter", permissions: ["events:chat"] });
    const v2 = { ...v1, version: "2.0.0", permissions: ["events:chat", "chat:send"] };
    const r = await open(/Plugins/, "Plugins", { pluginFiles: { "/downloads/counter.rogueplugin": v1, "/downloads/counter2.rogueplugin": v2 } });
    r.db.overlays.nextPick = "/downloads/counter.rogueplugin";
    await r.user.click(screen.getByRole("button", { name: "Install from file" }));
    let dlg = within(await screen.findByRole("dialog", { name: "Install Counter?" }));
    await r.user.click(dlg.getByRole("button", { name: "Install and allow" }));
    await waitFor(() => expect(r.db.plugins.installed[0]?.manifest.version).toBe("1.0.0"));

    r.db.overlays.nextPick = "/downloads/counter2.rogueplugin";
    await r.user.click(screen.getByRole("button", { name: "Install from file" }));
    dlg = within(await screen.findByRole("dialog", { name: "Update Counter?" }));
    expect(dlg.getByText("Installed: 1.0.0")).toBeInTheDocument();
    const items = dlg.getAllByRole("listitem");
    expect(items.find((li) => li.textContent?.includes("chat:send"))).toHaveTextContent("New");
    expect(items.find((li) => li.textContent?.includes("events:chat"))).not.toHaveTextContent("New");
    await r.user.click(dlg.getByRole("button", { name: "Update" }));
    await waitFor(() => expect(r.db.plugins.installed[0].manifest.version).toBe("2.0.0"));

    // A broken package is explained.
    r.db.overlays.nextPick = "/downloads/broken.zip";
    await r.user.click(screen.getByRole("button", { name: "Install from file" }));
    expect(await screen.findByText("plugin.json is missing from the package.")).toBeInTheDocument();
  });

  it("keeps secret settings out of view and shows failures", async () => {
    const r = await open(/Plugins/, "Plugins");
    await installExample(r, "Weather");
    expect(screen.getByRole("list", { name: "Permissions" })).toHaveTextContent("Only: api.open-meteo.com");
    await r.user.type(screen.getByLabelText("API key"), "s3cret");
    await r.user.click(screen.getByRole("button", { name: "Save settings" }));
    await waitFor(() => expect(r.db.plugins.secrets["app.roguestudio.weather/apiKey"]).toBe("s3cret"));
    expect(screen.getByLabelText("API key")).toHaveValue("");
    expect(screen.getByLabelText("API key")).toHaveAttribute("placeholder", "••••••••");
    expect(r.db.plugins.installed[0].settings).not.toHaveProperty("apiKey");

    r.db.plugins.installed[0].status = { state: "failed", message: "It kept running longer than allowed and was stopped." };
    expect(await screen.findByText("The plugin stopped", {}, { timeout: 4000 })).toBeInTheDocument();
    expect(screen.getByText(/kept running longer than allowed/)).toBeInTheDocument();
  });

  it("adds plugin steps and triggers to workflows", async () => {
    const r = await open(/Plugins/, "Plugins");
    await installExample(r, "Dice roller");
    await r.user.click(nav().getByRole("button", { name: /Automation/ }));
    await screen.findByRole("heading", { name: "Automation", level: 1 });
    await r.user.click(screen.getByRole("button", { name: "New workflow" }));
    const dlg = within(await screen.findByRole("dialog", { name: "New workflow" }));
    await r.user.click(dlg.getByRole("radio", { name: /Blank/ }));
    await r.user.click(dlg.getByRole("button", { name: "Create" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await r.user.selectOptions(screen.getByLabelText("Trigger"), "pluginEvent");
    await r.user.selectOptions(screen.getByLabelText("Event"), "app.roguestudio.dice::natural20");
    expect(screen.getByText("Use in steps: {payload.user}")).toBeInTheDocument();
    await r.user.selectOptions(screen.getByLabelText("Add step"), "pluginAction");
    const step = within(screen.getByRole("group", { name: "Step 2" }));
    await r.user.selectOptions(step.getByLabelText("Step"), "app.roguestudio.dice::roll");
    const sides = step.getByLabelText("Sides");
    expect(sides).toHaveValue(6);
    await r.user.clear(sides);
    await r.user.type(sides, "20");
    await r.user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(r.db.automation.workflows[0]).toMatchObject({
        trigger: { type: "pluginEvent", pluginId: "app.roguestudio.dice", event: "natural20" },
        actions: [{ type: "sendChat" }, { type: "pluginAction", pluginId: "app.roguestudio.dice", action: "roll", params: { sides: 20 } }],
      }),
    );
  });

  it("adds a plugin's widget to an overlay", async () => {
    const r = await open(/Plugins/, "Plugins");
    await installExample(r, "Chat poll");
    await r.user.click(nav().getByRole("button", { name: /Overlays/ }));
    await screen.findByRole("heading", { name: "Overlays", level: 1 });
    await r.user.click(screen.getAllByRole("button", { name: "New overlay" })[0]);
    const created = within(await screen.findByRole("dialog", { name: "New overlay" }));
    await r.user.click(created.getByRole("button", { name: "Create" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await r.user.click(await screen.findByRole("button", { name: "Add widget" }));
    const add = within(await screen.findByRole("dialog", { name: "Add widget" }));
    await r.user.click(await add.findByRole("button", { name: /Chat poll · Poll/ }));
    await waitFor(() => {
      const o = r.db.overlays.list.at(-1)!;
      const w = o.widgets.find((x) => x.name === "Chat poll · Poll");
      expect(w?.kind).toMatchObject({ type: "custom", html: "<div id=poll></div>" });
      expect(w && "js" in w.kind && w.kind.js).toContain('"plugin":"app.roguestudio.poll"');
      expect(w?.width).toBe(640);
    });
  });
});
