import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderApp } from "../test/render";

async function openSettings(tab: string) {
  const r = renderApp();
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  await r.user.click(within(screen.getByRole("navigation", { name: "Main" })).getByRole("button", { name: /Settings/ }));
  await r.user.click(await screen.findByRole("tab", { name: tab }));
  return r;
}

describe("profiles", () => {
  it("creates a profile from a template", async () => {
    const { user, db } = await openSettings("Profiles");
    await user.click(screen.getByRole("button", { name: "New profile" }));
    const dialog = screen.getByRole("dialog", { name: "New profile" });
    await user.type(within(dialog).getByLabelText("Name"), "Speedruns");
    await user.selectOptions(within(dialog).getByLabelText("Start from"), "gaming");
    await user.click(within(dialog).getByRole("button", { name: "Create" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(within(screen.getByRole("list", { name: "Profiles" })).getByText("Speedruns")).toBeInTheDocument();
    expect(db.profiles.find((p) => p.name === "Speedruns")?.settings.video.fps).toBe("60");
  });

  it("shows the backend's message for a duplicate name and keeps the dialog open", async () => {
    const { user } = await openSettings("Profiles");
    await user.click(screen.getByRole("button", { name: "New profile" }));
    const dialog = screen.getByRole("dialog", { name: "New profile" });
    await user.type(within(dialog).getByLabelText("Name"), "default");
    await user.click(within(dialog).getByRole("button", { name: "Create" }));
    expect(await within(dialog).findByText(/already exists/)).toBeInTheDocument();
  });

  it("does not allow deleting the last profile", async () => {
    await openSettings("Profiles");
    expect(screen.getByRole("button", { name: "Delete Default" })).toBeDisabled();
  });

  it("deleting the active profile activates another", async () => {
    const { user, db } = await openSettings("Profiles");
    await user.click(screen.getByRole("button", { name: "Duplicate Default" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Save" }));
    await within(screen.getByRole("list", { name: "Profiles" })).findByText("Default copy");
    await user.click(screen.getByRole("button", { name: "Delete Default" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(db.profiles).toHaveLength(1));
    expect(db.settings.activeProfileId).toBe(db.profiles[0].id);
    expect(screen.getByLabelText("Active profile")).toHaveDisplayValue("Default copy");
  });
});

describe("profile settings", () => {
  it("applies a preset and saves it", async () => {
    const { user, db } = await openSettings("Video");
    const save = screen.getByRole("button", { name: "Save changes" });
    expect(save).toBeDisabled();
    await user.click(screen.getByRole("radio", { name: /Gaming/ }));
    expect(save).toBeEnabled();
    await user.click(save);
    expect(await screen.findByText("Saved.")).toBeInTheDocument();
    expect(db.profiles[0].settings.video).toMatchObject({ outputWidth: 1280, outputHeight: 720, fps: "60" });
  });

  it("surfaces validation errors and does not persist invalid values", async () => {
    const { user, db } = await openSettings("Video");
    const w = screen.getByLabelText("Output (scaled) resolution width");
    await user.clear(w);
    await user.type(w, "1281");
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/even numbers/);
    expect(db.profiles[0].settings.video.outputWidth).toBe(1920);
    await user.click(screen.getByRole("button", { name: "Revert" }));
    expect(screen.getByLabelText("Output (scaled) resolution width")).toHaveValue(1920);
  });

  it("hides advanced colour options in Beginner Mode", async () => {
    await openSettings("Video");
    expect(screen.queryByLabelText("Colour format")).not.toBeInTheDocument();
  });

  it("warns about non-fragmented MP4 recordings", async () => {
    const { user } = await openSettings("Recording");
    await user.selectOptions(screen.getByLabelText("File format"), "mp4");
    expect(screen.getByText(/can make this file unreadable/)).toBeInTheDocument();
  });
});

describe("onboarding", () => {
  it("walks through setup and writes real configuration", async () => {
    const { user, db } = renderApp({ onboardingCompleted: false });
    await user.click(await screen.findByRole("button", { name: "Get started" }));
    await user.click(screen.getByRole("radio", { name: /used OBS/ }));
    await user.click(screen.getByRole("button", { name: "Continue" }));
    await user.type(await screen.findByLabelText("Profile name"), "Night Shift Streams");
    await user.click(screen.getByRole("radio", { name: /High quality/ }));
    await user.click(screen.getByRole("button", { name: "Continue" }));
    await user.click(await screen.findByRole("button", { name: "Check" }));
    expect(await screen.findByText(/stored, read and removed securely/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Continue" }));
    await user.click(await screen.findByRole("button", { name: "Open Rogue Studio" }));

    expect(await screen.findByRole("heading", { name: "Overview", level: 1 })).toBeInTheDocument();
    expect(db.settings.onboardingCompleted).toBe(true);
    expect(db.settings.uiMode).toBe("professional");
    expect(db.profiles[0].name).toBe("Night Shift Streams");
    expect(db.profiles[0].settings.video).toMatchObject({ outputHeight: 1080, fps: "60" });
  });

  it("can be skipped", async () => {
    const { user, db } = renderApp({ onboardingCompleted: false });
    await user.click(await screen.findByRole("button", { name: "Skip setup" }));
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    expect(db.settings.onboardingCompleted).toBe(true);
  });
});
