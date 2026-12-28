import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderApp } from "../test/render";

const nav = () => within(screen.getByRole("navigation", { name: "Main" }));

async function openAutomation() {
  const r = renderApp({ engineReady: true });
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  await r.user.click(nav().getByRole("button", { name: /Automation/ }));
  await screen.findByRole("heading", { name: "Automation", level: 1 });
  return r;
}

async function fromTemplate(r: Awaited<ReturnType<typeof openAutomation>>, label: string) {
  await r.user.click(screen.getByRole("button", { name: "New workflow" }));
  const dlg = within(await screen.findByRole("dialog", { name: "New workflow" }));
  await r.user.click(dlg.getByRole("radio", { name: new RegExp(label) }));
  await r.user.click(dlg.getByRole("button", { name: "Create" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
}

describe("automation", () => {
  it("creates workflows from templates", async () => {
    const r = await openAutomation();
    expect(screen.getByText("No workflows yet.")).toBeInTheDocument();
    await fromTemplate(r, "Thank raiders");
    expect(r.db.automation.workflows[0]).toMatchObject({ name: "Thank raiders", trigger: { type: "activity", kind: "raid" } });
    expect(screen.getByLabelText("Trigger")).toHaveValue("activity");
    expect(screen.getByRole("group", { name: "Step 1" })).toHaveTextContent("Send a chat message");
    // The death counter template makes two workflows.
    await fromTemplate(r, "Death counter");
    expect(r.db.automation.workflows.map((w) => w.name)).toEqual(["Thank raiders", "Count a death", "Show deaths"]);
    expect(r.db.automation.workflows[1].actions[0]).toEqual({ type: "setVariable", name: "deaths", op: "add", value: "1" });
    // A second copy gets a unique name.
    await fromTemplate(r, "Thank raiders");
    expect(r.db.automation.workflows.at(-1)?.name).toBe("Thank raiders 2");
  });

  it("edits the trigger, conditions and steps, and saves", async () => {
    const r = await openAutomation();
    await fromTemplate(r, "Blank");
    await r.user.selectOptions(screen.getByLabelText("Trigger"), "chatCommand");
    const cmd = screen.getByLabelText("Command");
    await r.user.clear(cmd);
    await r.user.type(cmd, "!scene");
    await r.user.selectOptions(screen.getByLabelText("Who can use it"), "moderator");
    await r.user.selectOptions(screen.getByLabelText("Add condition"), "live");
    await r.user.selectOptions(screen.getByLabelText("Add step"), "switchScene");
    await r.user.selectOptions(within(screen.getByRole("group", { name: "Step 2" })).getByLabelText("Scene"), "s1");
    await r.user.selectOptions(screen.getByLabelText("Add step"), "wait");
    await r.user.click(screen.getByRole("button", { name: "Move step 3 up" }));
    expect(screen.getByRole("group", { name: "Step 2" })).toHaveTextContent("Wait");
    await r.user.click(screen.getByRole("button", { name: "Remove step 1" }));
    expect(screen.getByText("Unsaved changes")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Run now" })).toBeDisabled();
    await r.user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(r.db.automation.workflows[0]).toMatchObject({
        trigger: { type: "chatCommand", command: "!scene", minRole: "moderator" },
        conditions: [{ type: "live", live: true }],
        actions: [{ type: "wait", seconds: 5 }, { type: "switchScene", sceneId: "s1" }],
      }),
    );
  });

  it("shows why a workflow can't be saved", async () => {
    const r = await openAutomation();
    await fromTemplate(r, "Blank");
    await r.user.click(screen.getByRole("button", { name: "Remove step 1" }));
    await r.user.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("Add at least one step.")).toBeInTheDocument();
    expect(r.db.automation.workflows[0].actions).toHaveLength(1);
  });

  it("runs now and shows the run log", async () => {
    const r = await openAutomation();
    await fromTemplate(r, "Record every stream");
    await r.user.click(screen.getByRole("button", { name: "Run now" }));
    const log = within(await screen.findByRole("list", { name: "Automation runs" }));
    expect(log.getByText("Record every stream")).toBeInTheDocument();
    expect(log.getByText("Done")).toBeInTheDocument();
    expect(log.getByText(/Start recording/)).toBeInTheDocument();
  });

  it("clears the run log after asking", async () => {
    const r = await openAutomation();
    await fromTemplate(r, "Record every stream");
    await r.user.click(screen.getByRole("button", { name: "Run now" }));
    await screen.findByRole("list", { name: "Automation runs" });
    await r.user.click(screen.getByRole("button", { name: "Clear log" }));
    await r.user.click(screen.getByRole("button", { name: "Keep" }));
    expect(r.db.automation.runs).toHaveLength(1);
    await r.user.click(screen.getByRole("button", { name: "Clear log" }));
    await r.user.click(screen.getByRole("button", { name: "Clear" }));
    expect(await screen.findByText("Nothing has run yet.")).toBeInTheDocument();
    expect(r.db.automation.runs).toHaveLength(0);
    expect(screen.queryByRole("button", { name: "Clear log" })).not.toBeInTheDocument();
  });

  it("turns workflows on and off and deletes them", async () => {
    const r = await openAutomation();
    await fromTemplate(r, "Thank raiders");
    await r.user.click(screen.getByRole("switch", { name: "Thank raiders on" }));
    await waitFor(() => expect(r.db.automation.workflows[0].enabled).toBe(false));
    await r.user.click(screen.getByRole("button", { name: "Delete" }));
    await r.user.click(within(await screen.findByRole("dialog", { name: "Delete workflow?" })).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(r.db.automation.workflows).toHaveLength(0));
  });

  it("shows webhook address and secret", async () => {
    const r = await openAutomation();
    await fromTemplate(r, "Blank");
    await r.user.selectOptions(screen.getByLabelText("Trigger"), "webhook");
    expect(screen.getByText("Save to get the webhook address and secret.")).toBeInTheDocument();
    await r.user.click(screen.getByRole("button", { name: "Save" }));
    const id = r.db.automation.workflows[0].id;
    expect(await screen.findByDisplayValue(`http://127.0.0.1:7470/hook/${id}`)).toBeInTheDocument();
    const secret = screen.getByLabelText("Secret") as HTMLInputElement;
    expect(secret.type).toBe("password");
    await r.user.click(screen.getByRole("button", { name: "Show secret" }));
    expect(secret.type).toBe("text");
    const before = secret.value;
    await r.user.click(screen.getByRole("button", { name: "New secret" }));
    await waitFor(() => expect((screen.getByLabelText("Secret") as HTMLInputElement).value).not.toBe(before));
  });

  it("sets and deletes variables", async () => {
    const r = await openAutomation();
    await r.user.type(screen.getByLabelText("Name", { selector: "#var-name" }), "deaths");
    await r.user.type(screen.getByLabelText("Value", { selector: "#var-value" }), "3");
    await r.user.click(screen.getByRole("button", { name: "Set" }));
    expect(await within(screen.getByRole("list", { name: "Variables" })).findByText("deaths = 3")).toBeInTheDocument();
    await r.user.type(screen.getByLabelText("Name", { selector: "#var-name" }), "bad name");
    await r.user.click(screen.getByRole("button", { name: "Set" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/letters, digits/);
    await r.user.click(screen.getByRole("button", { name: "Delete variable deaths" }));
    await waitFor(() => expect(r.db.automation.vars).toEqual({}));
  });

  it("chooses sources and widgets for steps", async () => {
    const r = await openAutomation();
    await fromTemplate(r, "Blank");
    await r.user.selectOptions(screen.getByLabelText("Add step"), "sourceVisibility");
    const step = within(screen.getByRole("group", { name: "Step 2" }));
    await r.user.selectOptions(step.getByLabelText("Scene"), "s1");
    const firstItem = r.db.collections[0].scenes[0].items[0];
    await r.user.selectOptions(step.getByLabelText("Source"), firstItem.id);
    await r.user.click(step.getByRole("radio", { name: "Hide" }));
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(r.db.automation.workflows[0].actions[1]).toEqual({ type: "sourceVisibility", sceneId: "s1", itemId: firstItem.id, visible: "off" }));
  });
});
