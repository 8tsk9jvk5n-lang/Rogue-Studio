import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { whenOf } from "../features/overview/ComingUp";
import type { MemoryBackendOptions } from "../test/memoryBackend";
import { renderApp } from "../test/render";

const HOUR = 3_600_000;
const cup = { id: "e1", name: "Rogue Events", title: "Winter cup", why: "You host it", at: Date.now() + 2 * HOUR, day: false };
const clip = { id: "a1", name: "Rogue Agency", title: "Three clips", why: "Work to hand in", at: Date.now() + 72 * HOUR, day: true };
const list = () => screen.queryByRole("list", { name: "Coming up" });

async function start(backup: MemoryBackendOptions["backup"] = {}) {
  const r = renderApp({ engineReady: true, backup });
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  return r;
}

afterEach(() => void vi.useRealTimers());

describe("coming up", () => {
  it("shows somebody's own list, and opens one by its number", async () => {
    const r = await start({ online: true, person: "Ada", ahead: [cup, clip] });
    const l = within(await screen.findByRole("list", { name: "Coming up" }));
    expect(l.getAllByRole("listitem").map((i) => i.querySelector("[title]")!.textContent)).toEqual(["Winter cup", "Three clips"]);
    expect(l.getByText("You host it, Rogue Events")).toBeInTheDocument();
    await r.user.click(l.getByRole("button", { name: "Open Winter cup" }));
    await waitFor(() => expect(r.db.backup.opened).toEqual(["e1"]));
  });

  it("isn't there, and asks nothing, without a sign-in or a yes", async () => {
    for (const backup of [{}, { online: true }, { online: true, person: "Ada" }, { person: "Ada", ahead: [cup] }]) {
      const r = await start(backup);
      const asked = vi.spyOn(r.backend, "comingUp");
      await act(async () => {});
      expect(list()).toBeNull();
      expect(screen.queryByText("Coming up")).toBeNull();
      if (!backup.person || !("online" in backup)) expect(asked).not.toHaveBeenCalled();
      r.unmount();
    }
  });

  it("says when there's nothing", async () => {
    await start({ online: true, person: "Ada", ahead: [] });
    expect(await screen.findByText("Nothing planned in the next 30 days.")).toBeInTheDocument();
  });

  it("keeps what it had when it can't be reached, and loses it with the sign-in", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const r = await start({ online: true, person: "Ada", ahead: [cup] });
    await screen.findByRole("list", { name: "Coming up" });
    r.db.backup.problem = "Can't be reached right now.";
    await act(() => vi.advanceTimersByTimeAsync(5 * 60_000 + 10));
    expect(list()).not.toBeNull();
    expect(screen.getByText(/this may have changed/)).toBeInTheDocument();
    r.db.backup.problem = null;
    await act(() => vi.advanceTimersByTimeAsync(5 * 60_000 + 10));
    expect(screen.queryByText(/this may have changed/)).toBeNull();
    r.db.backup.signedOut = true;
    await act(() => vi.advanceTimersByTimeAsync(5 * 60_000 + 10));
    expect(list()).toBeNull();
    expect(screen.getByText(/You're signed out of Rogue ID/)).toBeInTheDocument();
    await r.user.click(screen.getByRole("button", { name: "Sign in again" }));
    expect(await screen.findByRole("button", { name: "Sign in with Rogue ID" })).toBeInTheDocument();
  });

  it("says when, on the clock of who looks", () => {
    const now = new Date(2026, 11, 27, 20, 0).getTime();
    expect(whenOf({ at: new Date(2026, 11, 27, 22, 30).getTime(), day: false }, now)).toMatch(/^Today, /);
    expect(whenOf({ at: new Date(2026, 11, 28, 0, 5).getTime(), day: false }, now)).toMatch(/^Tomorrow, /);
    expect(whenOf({ at: now - 1, day: false }, now)).toBe("Now");
    expect(whenOf({ at: Date.UTC(2026, 11, 27), day: true }, now)).toBe("Today");
    expect(whenOf({ at: Date.UTC(2026, 11, 26), day: true }, now)).toBe("Late");
    expect(whenOf({ at: Date.UTC(2027, 0, 4), day: true }, now)).toMatch(/4/);
  });
});
