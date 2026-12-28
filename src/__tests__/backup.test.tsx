import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { MemoryBackendOptions } from "../test/memoryBackend";
import { renderApp } from "../test/render";

async function start(backup: MemoryBackendOptions["backup"] = {}, then: (r: ReturnType<typeof renderApp>) => void = () => {}) {
  const r = renderApp({ engineReady: true, backup });
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  then(r);
  await r.user.click(within(screen.getByRole("navigation", { name: "Main" })).getByRole("button", { name: /Settings/ }));
  await r.user.click(await screen.findByRole("tab", { name: "Backup" }));
  await screen.findByText("Backup in a file");
  return r;
}
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const one = (id: string, day: number) => ({ id, createdAt: Date.UTC(2026, 11, day, 12), bytes: 40_000, app: "0.1.0" });

describe("a backup in a file", () => {
  it("leaves viewers out unless asked", async () => {
    const r = await start();
    await r.user.click(button("Save a backup"));
    expect(await screen.findByText("Saved.")).toBeInTheDocument();
    await r.user.click(screen.getByRole("switch", { name: /Loyalty points/ }));
    await r.user.click(button("Save a backup"));
    await waitFor(() => expect(r.db.backup.files).toEqual([{ viewers: false }, { viewers: true }]));
  });

  it("shows what's in it before anything changes", async () => {
    const r = await start({ summary: { missingPlugins: ["Dice"], viewers: true } });
    await r.user.click(button("Put a backup back"));
    const dlg = within(await screen.findByRole("dialog", { name: "Put this backup back?" }));
    expect(dlg.getByText("3 in 1 collection")).toBeInTheDocument();
    expect(dlg.getByText("Dice")).toBeInTheDocument();
    expect(dlg.getByText(/loyalty points and automation variables too/)).toBeInTheDocument();
    await r.user.click(dlg.getByRole("button", { name: "Cancel" }));
    expect(r.db.backup.restored).toEqual([]);
    await r.user.click(button("Put a backup back"));
    await r.user.click(await screen.findByRole("button", { name: "Put back and restart" }));
    await waitFor(() => expect(r.db.backup.restored).toEqual(["/home/me/my.json"]));
  });

  it("says what's wrong", async () => {
    const r = await start({ problem: "This isn't a backup of Rogue Studio." });
    await r.user.click(button("Put a backup back"));
    expect(await screen.findByRole("alert")).toHaveTextContent("This isn't a backup of Rogue Studio.");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("is all there is in a build without online backups", async () => {
    await start();
    expect(screen.queryByText("Online backup")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Rogue ID/ })).not.toBeInTheDocument();
  });
});

describe("online backups", () => {
  it("need signing in, which can be cancelled", async () => {
    const r = await start({ online: true });
    await r.user.click(button("Sign in with Rogue ID"));
    expect(await screen.findByText("Waiting for your browser")).toBeInTheDocument();
    await r.user.click(button("Cancel"));
    expect(await screen.findByRole("alert")).toHaveTextContent("You didn't sign in");
    await r.user.click(button("Sign in with Rogue ID"));
    await waitFor(() => expect(r.db.backup.waiting).not.toBeNull());
    r.db.backup.waiting!.back("Ana");
    expect(await screen.findByText("Signed in as Ana")).toBeInTheDocument();
    expect(await screen.findByText("No online backups yet.")).toBeInTheDocument();
  });

  it("are made, put back and deleted", async () => {
    const r = await start({ online: true, person: "Ana", list: [one("b-old", 1)] });
    const list = await screen.findByRole("list", { name: "Online backups" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(1);
    expect(within(list).getByText(/39 KB, made with version 0.1.0/)).toBeInTheDocument();
    await r.user.click(button("Back up now"));
    expect(await screen.findByText("Saved online.")).toBeInTheDocument();
    expect(within(list).getAllByRole("listitem")).toHaveLength(2);

    await r.user.click(within(list).getAllByRole("button", { name: /Put back the backup of/ })[1]!);
    await r.user.click(await screen.findByRole("button", { name: "Put back and restart" }));
    await waitFor(() => expect(r.db.backup.restored).toEqual(["b-old"]));
  });

  it("are only deleted after a question", async () => {
    const r = await start({ online: true, person: "Ana", list: [one("a", 3), one("b", 2), one("c", 1)] });
    await screen.findByRole("list", { name: "Online backups" });
    await r.user.click(screen.getAllByRole("button", { name: /Delete the backup of/ })[0]!);
    await r.user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Cancel" }));
    expect(r.db.backup.list).toHaveLength(3);
    await r.user.click(screen.getAllByRole("button", { name: /Delete the backup of/ })[0]!);
    await r.user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(r.db.backup.list.map((b) => b.id)).toEqual(["b", "c"]));
    await r.user.click(button("Delete all online backups"));
    await r.user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Delete" }));
    expect(await screen.findByText("No online backups yet.")).toBeInTheDocument();
  });

  it("say it when the sign-in ended somewhere else, and offer it again", async () => {
    // Overview asked while it still counted; it ended before Settings opened.
    await start({ online: true, person: "Ana" }, (r) => void (r.db.backup.signedOut = true));
    expect(await screen.findByRole("alert")).toHaveTextContent("You're signed out of Rogue ID");
    expect(button("Sign in with Rogue ID")).toBeInTheDocument();
  });

  it("stay signed in when there's just no internet", async () => {
    const r = await start({ online: true, person: "Ana", problem: "Can't be reached right now." });
    expect(await screen.findByRole("alert")).toHaveTextContent("Can't be reached right now.");
    expect(screen.getByText("Signed in as Ana")).toBeInTheDocument();
    await r.user.click(button("Sign out"));
    expect(await screen.findByRole("button", { name: "Sign in with Rogue ID" })).toBeInTheDocument();
  });
});
