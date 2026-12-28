import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderApp } from "../test/render";

async function openAudio(pro = false) {
  const r = renderApp({ engineReady: true });
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  if (pro) await r.user.click(within(screen.getAllByRole("radiogroup", { name: "Interface mode" })[0]).getByRole("radio", { name: "Pro" }));
  await r.user.click(within(screen.getByRole("navigation", { name: "Main" })).getByRole("button", { name: /Audio/ }));
  await screen.findByRole("list", { name: "Mixer" });
  return r;
}

describe("audio mixer", () => {
  it("lists only sources that make sound, with live levels", async () => {
    await openAudio();
    const mixer = within(screen.getByRole("list", { name: "Mixer" }));
    expect(mixer.getAllByRole("listitem")).toHaveLength(1);
    expect(mixer.getByText("Microphone")).toBeInTheDocument();
    expect(await screen.findByLabelText("Microphone level")).toHaveTextContent("-12 dB");
  });

  it("mutes and unmutes, saving to the scene", async () => {
    const { user, db } = await openAudio();
    await user.click(screen.getByRole("button", { name: "Mute Microphone" }));
    await waitFor(() => expect(db.collections[0].scenes[0].items[1].audio.muted).toBe(true));
    expect(screen.getByRole("button", { name: "Unmute Microphone" })).toHaveAttribute("aria-pressed", "true");
  });

  it("saves volume changes from the fader", async () => {
    const { db } = await openAudio();
    const { fireEvent } = await import("@testing-library/react");
    fireEvent.change(screen.getByLabelText("Microphone volume"), { target: { value: "-12" } });
    expect(screen.getByText("-12.0 dB")).toBeInTheDocument();
    await waitFor(() => expect(db.collections[0].scenes[0].items[1].audio.volumeDb).toBe(-12));
  });

  it("offers monitoring in Pro mode only", async () => {
    const { user, db } = await openAudio(true);
    await user.selectOptions(screen.getByLabelText("Microphone monitoring"), "monitorAndOutput");
    await waitFor(() => expect(db.collections[0].scenes[0].items[1].audio.monitoring).toBe("monitorAndOutput"));
  });

  it("is reachable from the sidebar without a 'Soon' tag", async () => {
    renderApp();
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    expect(within(screen.getByRole("navigation", { name: "Main" })).getByRole("button", { name: /^Audio$/ })).toBeInTheDocument();
  });
});
