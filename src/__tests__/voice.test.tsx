import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { MemoryBackendOptions } from "../test/memoryBackend";
import { renderApp } from "../test/render";

const nav = () => within(screen.getByRole("navigation", { name: "Main" }));
const voice = () => within(screen.getByRole("region", { name: "Voice commands" }));

async function openAutomation(opts: MemoryBackendOptions = {}) {
  const r = renderApp({ engineReady: true, ...opts });
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  await r.user.click(nav().getByRole("button", { name: /Automation/ }));
  await screen.findByRole("heading", { name: "Automation", level: 1 });
  await screen.findByRole("region", { name: "Voice commands" });
  return r;
}

async function fromTemplate(r: Awaited<ReturnType<typeof openAutomation>>, label: string) {
  await r.user.click(screen.getByRole("button", { name: "New workflow" }));
  const dlg = within(await screen.findByRole("dialog", { name: "New workflow" }));
  await r.user.click(dlg.getByRole("radio", { name: new RegExp(label) }));
  await r.user.click(dlg.getByRole("button", { name: "Create" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
}

describe("voice commands", () => {
  it("downloads a model, listens, and runs the death counter by voice", async () => {
    const r = await openAutomation();
    expect(voice().getByRole("status", { name: "Voice status" })).toHaveTextContent("Off");
    expect(screen.queryByRole("button", { name: /Voice on/ })).not.toBeInTheDocument();
    await r.user.click(voice().getByRole("switch", { name: "Voice commands on" }));
    await waitFor(() => expect(voice().getByRole("status", { name: "Voice status" })).toHaveTextContent("Download the English voice model to start."));
    expect(r.db.settings.voice.enabled).toBe(true);
    await r.user.click(voice().getByRole("button", { name: "Download English model (41 MB)" }));
    await waitFor(() => expect(voice().getByRole("status", { name: "Voice status" })).toHaveTextContent("Add a workflow with a Voice command trigger."));
    expect(r.db.voice.installed.has("en-us")).toBe(true);

    await fromTemplate(r, "Voice death counter");
    expect(r.db.automation.workflows.map((w) => w.name)).toEqual(["Voice: add deaths", "Voice: reset deaths"]);
    expect(r.db.automation.workflows[0].trigger).toEqual({ type: "voiceCommand", phrases: ["death counter add {number}", "death counter plus {number}"] });
    await waitFor(() => expect(voice().getByRole("status", { name: "Voice status" })).toHaveTextContent('Say "rogue …"'), { timeout: 3000 });
    // The top bar shows the microphone is in use and leads back here.
    expect(await screen.findByRole("button", { name: /Voice on/ })).toBeInTheDocument();

    await r.hearVoice("rogue death counter add three");
    await r.hearVoice("Rogue, death counter plus one");
    expect(r.db.automation.vars.deaths).toBe("4");
    await waitFor(() => expect(voice().getByRole("list", { name: "Heard voice commands" })).toHaveTextContent('"rogue death counter add three" → Voice: add deaths'));
    // Speech without the wake word does nothing.
    await r.hearVoice("death counter add one");
    expect(r.db.automation.vars.deaths).toBe("4");
    await waitFor(() => expect(voice().getByRole("list", { name: "Heard voice commands" })).toHaveTextContent("Not a whole command."));
    await r.hearVoice("rogue death counter reset");
    expect(r.db.automation.vars.deaths).toBe("0");
  });

  it("edits voice phrases and warns about words the model doesn't know", async () => {
    const r = await openAutomation({ voice: { installed: ["en-us"], unknownWords: ["explode"] } });
    await fromTemplate(r, "Blank");
    await r.user.selectOptions(screen.getByLabelText("Trigger"), "voiceCommand");
    const phrase = screen.getByLabelText("Phrase");
    await r.user.type(phrase, "death counter explode");
    expect(await screen.findByText("Some words can't be heard")).toBeInTheDocument();
    expect(screen.getByText(/doesn't know "explode"/)).toBeInTheDocument();
    expect(screen.getByText(/Say:/)).toHaveTextContent('Say: "rogue, death counter explode"');
    await r.user.clear(phrase);
    await r.user.type(phrase, "death counter add {{number}");
    await waitFor(() => expect(screen.queryByText("Some words can't be heard")).not.toBeInTheDocument());
    expect(screen.getByText(/Say:/)).toHaveTextContent('Say: "rogue, death counter add one"');
    await r.user.click(screen.getByRole("button", { name: "+ Another way to say it" }));
    await r.user.type(screen.getByLabelText("Or say"), "deaths plus {{number}");
    await r.user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(r.db.automation.workflows[0].trigger).toEqual({ type: "voiceCommand", phrases: ["death counter add {number}", "deaths plus {number}"] }));
    // Digits are refused with a hint.
    await r.user.click(screen.getByRole("button", { name: "Remove phrase 2" }));
    fireEvent.change(screen.getByLabelText("Phrase"), { target: { value: "add 2" } });
    await r.user.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText(/Write numbers as words/)).toBeInTheDocument();
  });

  it("changes listening mode, microphone and language", async () => {
    const r = await openAutomation({ voice: { installed: ["en-us"] } });
    await r.user.click(voice().getByRole("button", { name: "Voice settings" }));
    expect(await voice().findByRole("option", { name: "USB Microphone (default)" })).toBeInTheDocument();
    await r.user.click(voice().getByRole("radio", { name: "Push to talk" }));
    expect(voice().getByLabelText("Push-to-talk key")).toHaveValue("F9");
    await r.user.selectOptions(voice().getByLabelText("Microphone"), "mic-cam");
    // Switching language swaps the default wake word.
    await r.user.click(voice().getByRole("radio", { name: "Wake word" }));
    await r.user.selectOptions(voice().getByLabelText("Language"), "es");
    expect(voice().getByLabelText("Wake word")).toHaveValue("estudio");
    await r.user.click(voice().getByRole("radio", { name: "Push to talk" }));
    await r.user.click(voice().getByRole("button", { name: "Save voice settings" }));
    await waitFor(() => expect(r.db.settings.voice).toMatchObject({ mode: "pushToTalk", pushToTalk: "F9", device: "mic-cam", language: "es", wakeWord: "estudio" }));
    expect(voice().getByRole("button", { name: "Save voice settings" })).toBeDisabled();
    // The Spanish model isn't installed yet.
    expect(voice().getByRole("button", { name: /Download Español model/ })).toBeInTheDocument();
  });

  it("explains when the speech library isn't bundled", async () => {
    const r = await openAutomation({ voice: { library: false } });
    expect(voice().getByText("Not included in this build")).toBeInTheDocument();
    await r.user.click(voice().getByRole("switch", { name: "Voice commands on" }));
    await waitFor(() => expect(voice().getByRole("status", { name: "Voice status" })).toHaveTextContent("isn't included in this build"));
    expect(voice().getByRole("button", { name: /Download English model/ })).toBeDisabled();
  });
});
