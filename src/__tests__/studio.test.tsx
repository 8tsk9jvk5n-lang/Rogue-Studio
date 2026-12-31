import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderApp } from "../test/render";

async function openStudio() {
  const r = renderApp({ engineReady: true });
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  await r.user.click(within(screen.getByRole("navigation", { name: "Main" })).getByRole("button", { name: /Studio/ }));
  await screen.findByRole("button", { name: "Start test stream" });
  return r;
}

describe("studio with a running engine", () => {
  it("shows the engine name and real device lists", async () => {
    await openStudio();
    expect(screen.getByTitle("Media engine: libobs 30.2.3")).toHaveTextContent("Ready");
    const row = screen.getByText("Displays").closest("li")!;
    await (await import("@testing-library/user-event")).default.setup().click(within(row).getByRole("button", { name: "Check" }));
    expect(await within(row).findByText(/Display 1 \(1920×1080\)/)).toBeInTheDocument();
  });

  it("starts a test stream, shows measured stats, and stops", async () => {
    const { user, db } = await openStudio();
    await user.type(screen.getByLabelText("Server URL"), "rtmp://live.twitch.tv/app");
    await user.type(screen.getByLabelText("Stream key"), "live_123_abc");
    await user.click(screen.getByRole("button", { name: "Start test stream" }));
    expect(await screen.findByRole("button", { name: "Stop stream" })).toBeInTheDocument();
    expect(db.lastStream).toMatchObject({ serverUrl: "rtmp://live.twitch.tv/app", streamKey: "live_123_abc", videoBitrateKbps: 4500 });
    expect(await screen.findByText("● Live", {}, { timeout: 3000 })).toBeInTheDocument();
    expect(await screen.findByText(/4,410 kbps/, {}, { timeout: 3000 })).toBeInTheDocument();
    expect(screen.getByLabelText("Stream key")).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Stop stream" }));
    await waitFor(() => expect(db.stream).toBeNull());
    expect(await screen.findByRole("button", { name: "Start test stream" })).toBeInTheDocument();
  });

  it("shows the backend's validation message for a bad server URL", async () => {
    const { user, db } = await openStudio();
    await user.type(screen.getByLabelText("Server URL"), "http://example.com");
    await user.type(screen.getByLabelText("Stream key"), "k");
    await user.click(screen.getByRole("button", { name: "Start test stream" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/rtmp:\/\//);
    expect(db.stream).toBeNull();
  });

  it("does not put the stream key in a plain text field", async () => {
    await openStudio();
    expect(screen.getByLabelText("Stream key")).toHaveAttribute("type", "password");
  });
});

describe("program preview", () => {
  it("turns the engine preview on while Studio is open and off when leaving", async () => {
    const { user, db } = await openStudio();
    await waitFor(() => expect(db.previewOn).toBe(true));
    expect(await screen.findByAltText("Program preview")).toBeInTheDocument();
    await user.click(within(screen.getByRole("navigation", { name: "Main" })).getByRole("button", { name: /Overview/ }));
    await waitFor(() => expect(db.previewOn).toBe(false));
  });

  it("explains the empty preview when no engine is running", async () => {
    const { renderApp } = await import("../test/render");
    const r = renderApp();
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    await r.user.click(within(screen.getByRole("navigation", { name: "Main" })).getByRole("button", { name: /Studio/ }));
    expect(await screen.findByText("The preview appears when the media engine is running.")).toBeInTheDocument();
    expect(r.db.previewOn).toBe(false);
  });
});
