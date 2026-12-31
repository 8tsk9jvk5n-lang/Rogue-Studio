// The picture sizes people use, for the lists in Settings › Video.

export interface Size {
  w: number;
  h: number;
  /** What people call it. */
  name?: string;
}

/** What the backend accepts (crates/rogue-studio-core/src/settings.rs). */
export const MIN_SIDE = 128;
export const MAX_SIDE = 7680;

const s = (w: number, h: number, name?: string): Size => ({ w, h, name });

export const RESOLUTIONS: { group: string; sizes: Size[] }[] = [
  {
    group: "Widescreen 16:9",
    sizes: [
      s(256, 144, "144p"), s(426, 240, "240p"), s(640, 360, "360p"), s(848, 480), s(854, 480, "480p"), s(960, 540, "540p"), s(1024, 576, "576p"),
      s(1152, 648), s(1280, 720, "720p HD"), s(1360, 768), s(1366, 768), s(1536, 864, "864p"), s(1600, 900, "900p"), s(1664, 936, "936p"),
      s(1920, 1080, "1080p Full HD"), s(2048, 1152), s(2560, 1440, "1440p QHD"), s(2880, 1620), s(3200, 1800), s(3840, 2160, "4K UHD"),
      s(5120, 2880, "5K"), s(6144, 3456, "6K"), s(7680, 4320, "8K"),
    ],
  },
  {
    group: "Vertical 9:16 (TikTok, Shorts, Reels)",
    sizes: [s(360, 640), s(540, 960), s(720, 1280, "720p"), s(1080, 1920, "1080p"), s(1440, 2560, "1440p"), s(2160, 3840, "4K"), s(4320, 7680, "8K")],
  },
  {
    group: "Square and portrait (Instagram, Facebook)",
    sizes: [s(720, 720), s(1080, 1080, "Square"), s(1440, 1440, "Square"), s(2160, 2160, "Square"), s(1080, 1350, "4:5"), s(1080, 1440, "3:4")],
  },
  {
    group: "Ultrawide 21:9",
    sizes: [s(1280, 540), s(1920, 800), s(2560, 1080, "UWFHD"), s(3440, 1440, "UWQHD"), s(3840, 1600), s(5120, 2160, "5K2K")],
  },
  { group: "Super ultrawide 32:9", sizes: [s(2560, 720), s(3840, 1080), s(3840, 1200), s(5120, 1440), s(7680, 2160)] },
  {
    group: "Laptops and monitors 16:10",
    sizes: [s(1280, 800, "Steam Deck"), s(1440, 900), s(1680, 1050), s(1920, 1200), s(2304, 1440), s(2560, 1600), s(2880, 1800), s(3072, 1920), s(3840, 2400)],
  },
  {
    group: "MacBook, iMac and other Apple screens",
    sizes: [s(2560, 1664, "MacBook Air 13"), s(2880, 1864, "MacBook Air 15"), s(3024, 1964, "MacBook Pro 14"), s(3456, 2234, "MacBook Pro 16"), s(4480, 2520, "iMac 24"), s(6016, 3384, "Pro Display")],
  },
  { group: "Surface and other 3:2", sizes: [s(1920, 1280), s(2160, 1440), s(2256, 1504), s(2496, 1664), s(2736, 1824), s(2880, 1920), s(3000, 2000), s(3240, 2160)] },
  {
    group: "Classic 4:3 and 5:4",
    sizes: [s(320, 240), s(640, 480), s(800, 600), s(1024, 768), s(1152, 864), s(1280, 960), s(1280, 1024, "5:4"), s(1400, 1050), s(1440, 1080), s(1600, 1200), s(1920, 1440), s(2048, 1536)],
  },
  { group: "Television and cinema", sizes: [s(720, 480, "NTSC DVD"), s(720, 576, "PAL DVD"), s(2048, 1080, "2K cinema"), s(4096, 2160, "4K cinema")] },
];

export const sizeKey = (w: number, h: number) => `${w}x${h}`;
export const sizeLabel = ({ w, h, name }: Size) => (name ? `${w} × ${h} · ${name}` : `${w} × ${h}`);

const same = (a: Size, w: number, h: number) => a.w === w && a.h === h;
export const known = (w: number, h: number) => RESOLUTIONS.some((g) => g.sizes.some((x) => same(x, w, h)));

/** An even size close to w × h, as video needs. */
export const even = (n: number) => Math.max(MIN_SIDE, Math.min(MAX_SIDE, 2 * Math.round(n / 2)));

/** The same shape, or so close that nobody sees it (1366 × 768 and 1920 × 1080): within 1.5%. */
export const sameShape = (a: { w: number; h: number }, b: { w: number; h: number }) => Math.abs((a.w * b.h) / (a.h * b.w) - 1) <= 0.015;

/** The width that's really sent: libobs rounds the output's width down to a multiple of 4 (854 → 852). */
export const sentWidth = (w: number) => w - (w % 4);

/** Sizes to send, for a canvas: what fits in it and has its shape, so nothing is stretched. */
export function outputSizes(canvas: { w: number; h: number }): Size[] {
  const own = RESOLUTIONS.flatMap((g) => g.sizes).filter((x) => x.w <= canvas.w && x.h <= canvas.h && sameShape(x, canvas));
  // The usual heights in this shape, where the list has none.
  const extra = [2160, 1440, 1080, 936, 900, 720, 540, 480, 360]
    .map((h) => ({ w: even((h * canvas.w) / canvas.h), h }))
    .filter((x) => x.h < canvas.h && !own.some((o) => o.h === x.h));
  const full = own.some((x) => same(x, canvas.w, canvas.h)) ? [] : [{ ...canvas, name: "same as the canvas" }];
  const out: Size[] = [];
  for (const x of [...full, ...own, ...extra]) {
    const w = sentWidth(x.w);
    if (!out.some((o) => same(o, w, x.h))) out.push({ ...x, w });
  }
  return out.sort((a, b) => b.w * b.h - a.w * a.h);
}
