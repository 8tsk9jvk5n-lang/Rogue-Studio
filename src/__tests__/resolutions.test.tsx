import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { MAX_SIDE, MIN_SIDE, RESOLUTIONS, known, outputSizes, sameShape } from "../lib/resolutions";
import { renderApp } from "../test/render";

const all = RESOLUTIONS.flatMap((g) => g.sizes);

describe("the list of sizes", () => {
  it("has only sizes that video can have, each once", () => {
    for (const { w, h } of all) {
      expect([w % 2, h % 2], `${w}×${h}`).toEqual([0, 0]);
      expect(Math.min(w, h)).toBeGreaterThanOrEqual(MIN_SIDE);
      expect(Math.max(w, h)).toBeLessThanOrEqual(MAX_SIDE);
    }
    expect(new Set(all.map((x) => `${x.w}x${x.h}`)).size).toBe(all.length);
  });

  it("has everything from 144p to 8K, vertical, square and ultrawide", () => {
    for (const [w, h] of [[256, 144], [854, 480], [1280, 720], [1920, 1080], [2560, 1440], [3840, 2160], [7680, 4320], [1080, 1920], [1080, 1080], [3440, 1440], [5120, 1440], [1920, 1200], [1024, 768]]) expect(known(w, h), `${w}×${h}`).toBe(true);
  });

  it("offers outputs in the canvas's shape, biggest first, as they're really sent", () => {
    const hd = outputSizes({ w: 1920, h: 1080 }).map((x) => `${x.w}x${x.h}`);
    expect(hd[0]).toBe("1920x1080");
    expect(hd).toEqual(expect.arrayContaining(["1664x936", "1280x720", "852x480"]));
    expect(hd).not.toContain("2560x1440");
    for (const canvas of [...all, { w: 1234, h: 998 }])
      for (const o of outputSizes(canvas)) {
        expect(o.w % 4, `${o.w}×${o.h}`).toBe(0);
        expect(o.w <= canvas.w && o.h <= canvas.h && sameShape(o, canvas), `${canvas.w}×${canvas.h} → ${o.w}×${o.h}`).toBe(true);
      }
  });
});

async function openVideo() {
  const r = renderApp({ engineReady: true });
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  // The size in the top bar leads there.
  await r.user.click(screen.getByRole("button", { name: "Active output format" }));
  await screen.findByLabelText("Canvas (base) resolution");
  return r;
}

describe("choosing a size", () => {
  it("takes a vertical canvas, and the output goes along", async () => {
    const { user, db } = await openVideo();
    await user.selectOptions(screen.getByLabelText("Canvas (base) resolution"), "1080x1920");
    expect(screen.getByLabelText("Output (scaled) resolution")).toHaveValue("1080x1920");
    await user.selectOptions(screen.getByLabelText("Output (scaled) resolution"), "720x1280");
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(db.profiles[0].settings.video).toMatchObject({ baseWidth: 1080, baseHeight: 1920, outputWidth: 720, outputHeight: 1280 }));
  });

  it("offers the size of your own screen, and warns when the picture would be stretched", async () => {
    const { user } = await openVideo();
    const canvas = screen.getByLabelText("Canvas (base) resolution");
    const own = await within(canvas).findByRole("group", { name: "Your screens" });
    expect(within(own).getByRole("option", { name: "3440 × 1440 · screen 1" })).toBeInTheDocument();
    await user.clear(screen.getByLabelText("Output (scaled) resolution height"));
    await user.type(screen.getByLabelText("Output (scaled) resolution height"), "600");
    expect(screen.getByText(/will look stretched/)).toBeInTheDocument();
  });
});
