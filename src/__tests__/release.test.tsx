import { act, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { MemoryBackendOptions } from "../test/memoryBackend";
import { renderApp } from "../test/render";

const nav = () => within(screen.getByRole("navigation", { name: "Main" }));

async function start(opts: MemoryBackendOptions = {}) {
  const r = renderApp({ engineReady: true, ...opts });
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  return r;
}

async function settingsTab(r: Awaited<ReturnType<typeof start>>, tab: string) {
  await r.user.click(nav().getByRole("button", { name: /Settings/ }));
  await screen.findByRole("heading", { name: "Settings", level: 1 });
  await r.user.click(screen.getByRole("tab", { name: tab }));
}

const report = (id: string, kind: "panic" | "unclean", summary: string, text: string) => ({ summary: { id, atMs: 1_766_000_000_000, kind, summary }, text });

describe("crash reports", () => {
  it("mentions the last crash once and leads to the report", async () => {
    const r = await start({
      crashes: { unseen: true, canReport: true, reports: [report("1-unclean.txt", "unclean", "Rogue Studio didn't close normally", "Kind: unclean shutdown\nEnd of the log before that:\nINFO going live")] },
    });
    const notice = await screen.findByRole("status", { name: "Crash notice" });
    expect(notice).toHaveTextContent("didn't close normally last time");
    expect(notice).toHaveTextContent("nothing was sent");
    await r.user.click(within(notice).getByRole("button", { name: "View report" }));
    expect(await screen.findByRole("tab", { name: "Crash reports", selected: true })).toBeInTheDocument();
    expect(screen.queryByRole("status", { name: "Crash notice" })).not.toBeInTheDocument();
    expect(r.db.crashes.unseen).toBe(false);

    await r.user.click(await screen.findByRole("button", { name: /View report from/ }));
    const dlg = within(await screen.findByRole("dialog", { name: "Crash report" }));
    expect(dlg.getByLabelText("Report text")).toHaveTextContent("INFO going live");
    await r.user.click(dlg.getByRole("button", { name: "Report on the website" }));
    expect(r.db.crashes.reported).toEqual(["1-unclean.txt"]);
    await r.user.click(dlg.getByRole("button", { name: "Close" }));

    await r.user.click(screen.getByRole("button", { name: "Open folder" }));
    expect(r.db.crashes.openedFolder).toBe(1);
    await r.user.click(screen.getByRole("button", { name: /Delete report from/ }));
    expect(await screen.findByText("No crash reports.")).toBeInTheDocument();
  });

  it("shows no notice when nothing new happened, and no report button without an address", async () => {
    const r = await start({ crashes: { unseen: false, reports: [report("2-panic.txt", "panic", "index out of bounds", "What happened: index out of bounds")] } });
    expect(screen.queryByRole("status", { name: "Crash notice" })).not.toBeInTheDocument();
    await settingsTab(r, "Crash reports");
    expect(await screen.findByText("index out of bounds")).toBeInTheDocument();
    expect(screen.getByText(/error inside Rogue Studio/)).toBeInTheDocument();
    await r.user.click(screen.getByRole("button", { name: /View report from/ }));
    const dlg = within(await screen.findByRole("dialog", { name: "Crash report" }));
    expect(dlg.queryByRole("button", { name: "Report on the website" })).not.toBeInTheDocument();
    expect(dlg.getByRole("button", { name: "Copy" })).toBeInTheDocument();
  });
});

describe("updates", () => {
  it("explains builds without updates", async () => {
    const r = await start();
    await settingsTab(r, "Updates");
    expect(await screen.findByText("Updates aren't set up in this build")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Check for updates" })).not.toBeInTheDocument();
  });

  it("checks, offers and installs an update", async () => {
    const r = await start({ updates: { configured: true, available: { version: "0.2.0", notes: "Faster overlays.", date: null } } });
    await settingsTab(r, "Updates");
    const toggle = await screen.findByRole("switch", { name: "Check for updates when Rogue Studio starts" });
    expect(toggle).toBeChecked();
    await r.user.click(toggle);
    await waitFor(() => expect(r.db.settings.checkUpdates).toBe(false));
    await r.user.click(screen.getByRole("button", { name: "Check for updates" }));
    const box = within(await screen.findByLabelText("Available update"));
    expect(box.getByText(/Version 0.2.0 is available/)).toBeInTheDocument();
    expect(box.getByText("Faster overlays.")).toBeInTheDocument();
    await r.user.click(box.getByRole("button", { name: "Install and restart" }));
    await waitFor(() => expect(r.db.updates.installed).toBe(true));
  });

  it("says when you're up to date, shows errors, and announces updates found at start", async () => {
    const r = await start({ updates: { configured: true, available: null } });
    await settingsTab(r, "Updates");
    await r.user.click(await screen.findByRole("button", { name: "Check for updates" }));
    expect(await screen.findByText("You have the newest version.")).toBeInTheDocument();
    r.db.updates.checkError = "Couldn't check for updates: offline";
    await r.user.click(screen.getByRole("button", { name: "Check for updates" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("offline");

    // The startup check found one: a notice leads to the Updates tab.
    await r.user.click(nav().getByRole("button", { name: /Overview/ }));
    act(() => r.db.updates.availableListeners.forEach((f) => f({ version: "0.3.0", notes: "", date: null })));
    const notice = await screen.findByRole("status", { name: "Update notice" });
    expect(notice).toHaveTextContent("Rogue Studio 0.3.0 is available.");
    await r.user.click(within(notice).getByRole("button", { name: "See what's new" }));
    expect(await screen.findByRole("tab", { name: "Updates", selected: true })).toBeInTheDocument();
  });

  it("switches tabs when the notice is used while Settings is already open", async () => {
    const r = await start({ updates: { configured: true, available: null } });
    await settingsTab(r, "About");
    act(() => r.db.updates.availableListeners.forEach((f) => f({ version: "0.3.0", notes: "", date: null })));
    const notice = await screen.findByRole("status", { name: "Update notice" });
    await r.user.click(within(notice).getByRole("button", { name: "See what's new" }));
    expect(await screen.findByRole("tab", { name: "Updates", selected: true })).toBeInTheDocument();
    expect(screen.queryByRole("status", { name: "Update notice" })).not.toBeInTheDocument();
  });
});

describe("about", () => {
  it("shows the version, licence and third-party notices", async () => {
    const r = await start();
    await settingsTab(r, "About");
    expect(await screen.findByText("Rogue Studio 0.1.0")).toBeInTheDocument();
    expect(screen.getByText(/GNU General Public License, version 2 or later/)).toBeInTheDocument();
    await r.user.click(screen.getByRole("button", { name: "Third-party notices" }));
    const dlg = within(await screen.findByRole("dialog", { name: "Third-party notices" }));
    expect(dlg.getByLabelText("Third-party notices")).toHaveTextContent("tauri");
    await r.user.click(dlg.getByRole("button", { name: "Close" }));
    await r.user.click(screen.getByRole("button", { name: "Licence" }));
    expect(within(await screen.findByRole("dialog", { name: "Licence" })).getByText(/GNU GENERAL PUBLIC LICENSE/)).toBeInTheDocument();
  });
});
