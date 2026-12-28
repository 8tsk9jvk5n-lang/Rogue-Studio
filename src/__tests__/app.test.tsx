import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { SECTIONS } from "../app/sections";
import { BackendError, NOT_IN_DESKTOP, tauriBackend, toBackendError } from "../lib/backend";
import { renderApp } from "../test/render";

const nav = () => screen.getByRole("navigation", { name: "Main" });

describe("shell and navigation", () => {
  it("lists all twelve sections in the specified order", async () => {
    renderApp();
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    const labels = within(nav()).getAllByRole("button").map((b) => b.textContent?.replace(/(Soon|M\d)$/, ""));
    expect(labels).toEqual(SECTIONS.map((s) => s.label));
    expect(labels).toHaveLength(12);
  });

  it("navigates and persists the last opened section", async () => {
    const { user, db } = renderApp();
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    await user.click(within(nav()).getByRole("button", { name: /Plugins/ }));
    expect(await screen.findByRole("heading", { name: "Plugins", level: 1 })).toBeInTheDocument();
    expect(within(nav()).getByRole("button", { name: /Plugins/ })).toHaveAttribute("aria-current", "page");
    await waitFor(() => expect(db.settings.lastSection).toBe("plugins"));
  });

  it("restores the last section on startup", async () => {
    const { db, unmount } = renderApp();
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    unmount();
    db.settings.lastSection = "settings";
    // A new provider over the same backend simulates a restart.
    const { render } = await import("@testing-library/react");
    const { AppProvider } = await import("../app/AppContext");
    const { App } = await import("../app/App");
    const { createMemoryBackend } = await import("../test/memoryBackend");
    const mem = createMemoryBackend();
    Object.assign(mem.db.settings, { lastSection: "settings" });
    render(<AppProvider backend={mem.backend}><App /></AppProvider>);
    expect(await screen.findByRole("tablist", { name: "Settings sections" })).toBeInTheDocument();
  });

  it("keeps Go Live and Record disabled with an explanation without an engine", async () => {
    renderApp();
    const live = await screen.findByRole("button", { name: /Go Live/ });
    expect(live).toBeDisabled();
    expect(live).toHaveAccessibleDescription(/media engine/i);
    expect(screen.getByRole("button", { name: "Record" })).toBeDisabled();
  });

  it("switches interface mode and persists it", async () => {
    const { user, db } = renderApp();
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    const group = screen.getAllByRole("radiogroup", { name: "Interface mode" })[0];
    await user.click(within(group).getByRole("radio", { name: "Pro" }));
    await waitFor(() => expect(db.settings.uiMode).toBe("professional"));
    // Every section is available: no "Soon" or milestone badges in either mode.
    expect(within(nav()).queryByText(/^(M\d+|Soon)$/)).toBeNull();
  });
});

describe("honest states", () => {
  it("shows the engine as not installed and never lists fake devices", async () => {
    const { user } = renderApp();
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    await user.click(within(nav()).getByRole("button", { name: /Studio/ }));
    expect(await screen.findByText("The media engine is not available")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Start test stream" })).not.toBeInTheDocument();
    const checks = screen.getAllByRole("button", { name: "Check" });
    await user.click(checks[0]);
    // Notice + the camera row's own error: the probe reports the engine's refusal verbatim.
    expect((await screen.findAllByText(/No media engine is bundled/)).length).toBe(2);
    expect(screen.queryByText("None found.")).not.toBeInTheDocument();
  });

  it("reports the output as offline instead of inventing statistics", async () => {
    renderApp();
    expect(await screen.findByText("Offline")).toBeInTheDocument();
    expect(screen.queryByText(/kbps/)).not.toBeInTheDocument();
  });

  it("shows a recovery screen when the database cannot open", async () => {
    renderApp({ startupError: { code: "schema_too_new", message: "This database was created by a newer version." } });
    expect(await screen.findByText("Rogue Studio could not open its settings")).toBeInTheDocument();
    expect(screen.getByText("schema_too_new")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Try again" })).toBeInTheDocument();
  });
});

describe("backend adapter", () => {
  it("refuses to run outside the desktop runtime rather than faking data", async () => {
    await expect(tauriBackend.getBootstrap()).rejects.toMatchObject({ code: NOT_IN_DESKTOP.code });
  });

  it("normalises error shapes", () => {
    expect(toBackendError({ code: "validation", message: "x" })).toBeInstanceOf(BackendError);
    expect(toBackendError("boom").message).toBe("boom");
    expect(toBackendError(new Error("e")).code).toBe("unknown");
  });
});
