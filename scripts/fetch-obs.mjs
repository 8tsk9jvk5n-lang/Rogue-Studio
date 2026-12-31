#!/usr/bin/env node
// Downloads the official OBS Studio release for this platform, verifies its
// SHA-256, and copies the libobs runtime Rogue Studio needs into
// src-tauri/obs/ (Windows) or src-tauri/obs-macos/ (macOS app bundle parts).
//
//   node scripts/fetch-obs.mjs            # current platform
//   node scripts/fetch-obs.mjs --arch x64 # macOS Intel
//
// Only plugins on Rogue Studio's allowlist are copied (see
// crates/rogue-studio-engine-obs/src/platform.rs). OBS is GPL-2.0-or-later,
// the same licence as Rogue Studio.

import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { cpSync, createReadStream, existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const VERSION = "30.2.3";
const RELEASES = {
  windows: { file: `OBS-Studio-${VERSION}-Windows.zip`, sha256: "c5bf721258f6d8b2342ed39f04e65cdd3a07a9d1300654471d4be91d87fee65b" },
  "macos-arm64": { file: `OBS-Studio-${VERSION}-macOS-Apple.dmg`, sha256: "6714f8fcbc8dc1f6b92ac1da58e2c7570dc65fefb819d68536375711973be0fb" },
  "macos-x64": { file: `OBS-Studio-${VERSION}-macOS-Intel.dmg`, sha256: "656e7b06bf6060e6bee101e7917ca50701656fb6fe9788bceb3376f24595e9d3" },
};
const PLUGINS = {
  windows: ["image-source", "obs-ffmpeg", "obs-filters", "obs-outputs", "obs-transitions", "obs-x264", "rtmp-services", "obs-text", "win-capture", "win-dshow", "win-wasapi", "obs-qsv11", "coreaudio-encoder"],
  macos: ["image-source", "obs-ffmpeg", "obs-filters", "obs-outputs", "obs-transitions", "obs-x264", "rtmp-services", "text-freetype2", "mac-capture", "mac-avcapture", "mac-videotoolbox", "coreaudio-encoder"],
};

// Chromium's own interface texts are in locales/; the program only needs one.
const BROWSER_FILES = [
  "obs-browser.dll", "obs-browser-page.exe", "libcef.dll", "chrome_elf.dll", "libEGL.dll", "libGLESv2.dll", "icudtl.dat", "resources.pak",
  "chrome_100_percent.pak", "chrome_200_percent.pak", "snapshot_blob.bin", "v8_context_snapshot.bin", "locales/en-US.pak",
];

const root = resolve(import.meta.dirname, "..");
const arg = (name) => {
  const i = process.argv.indexOf(name);
  return i > 0 ? process.argv[i + 1] : undefined;
};
const arch = arg("--arch") ?? process.arch;
// --platform windows lets the Windows extraction be tested elsewhere;
// --archive <file> reuses an already downloaded release.
const platform =
  arg("--platform") ?? (process.platform === "win32" ? "windows" : process.platform === "darwin" ? `macos-${arch === "arm64" ? "arm64" : "x64"}` : null);
if (!platform) {
  console.error("On Linux, install libobs from your distribution instead: sudo apt install libobs-dev obs-plugins");
  process.exit(1);
}
const release = RELEASES[platform];
const work = mkdtempSync(join(tmpdir(), "rogue-obs-"));
const archive = arg("--archive") ? resolve(arg("--archive")) : join(work, release.file);

async function download() {
  const url = `https://github.com/obsproject/obs-studio/releases/download/${VERSION}/${release.file}`;
  console.log(`Downloading ${url}`);
  const res = await fetch(url);
  if (!res.ok) throw new Error(`Download failed: HTTP ${res.status}`);
  writeFileSync(archive, Buffer.from(await res.arrayBuffer()));
}

async function verify() {
  const hash = createHash("sha256");
  await new Promise((ok, fail) => createReadStream(archive).on("data", (d) => hash.update(d)).on("end", ok).on("error", fail));
  const got = hash.digest("hex");
  if (got !== release.sha256) throw new Error(`Checksum mismatch for ${release.file}: expected ${release.sha256}, got ${got}`);
  console.log("Checksum verified.");
}

function extractWindows() {
  const unpacked = join(work, "obs");
  mkdirSync(unpacked);
  // bsdtar ships with Windows 10+ and reads zip files.
  if (process.platform === "win32") execFileSync(windowsTar(), ["-xf", archive, "-C", unpacked], { stdio: "inherit" });
  else execFileSync("unzip", ["-q", archive, "-d", unpacked], { stdio: "inherit" });
  const out = join(root, "src-tauri", "obs");
  rmSync(out, { recursive: true, force: true });
  // OBS's own UI (obs64.exe and most of Qt) is not needed: Rogue Studio only
  // loads libobs and the allowlisted plugins.
  const skip = /(\.pdb|obs64\.exe|[\\/]Qt6[^\\/]*\.dll|obs-frontend-api\.dll|obs-scripting\.dll|[\\/](iconengines|imageformats|platforms|styles)([\\/]|$))$/i;
  cpSync(join(unpacked, "bin", "64bit"), join(out, "bin", "64bit"), { recursive: true, filter: (p) => !skip.test(p) });
  cpSync(join(unpacked, "data", "libobs"), join(out, "data", "libobs"), { recursive: true });
  for (const name of PLUGINS.windows) {
    const dll = join(unpacked, "obs-plugins", "64bit", `${name}.dll`);
    if (!existsSync(dll)) continue; // not every release ships every plugin
    cpSync(dll, join(out, "obs-plugins", "64bit", `${name}.dll`));
    const data = join(unpacked, "data", "obs-plugins", name);
    if (existsSync(data)) cpSync(data, join(out, "data", "obs-plugins", name), { recursive: true, filter: (p) => !p.endsWith(".pdb") });
  }
  // Web pages in a scene: obs-browser with Chromium (CEF), and the libraries
  // it's linked to. OBS's own windows stay out; only their code is loaded.
  const from = join(unpacked, "obs-plugins", "64bit");
  const to = join(out, "obs-plugins", "64bit");
  for (const f of BROWSER_FILES) cpSync(join(from, f), join(to, f), { recursive: true });
  cpSync(join(unpacked, "data", "obs-plugins", "obs-browser"), join(out, "data", "obs-plugins", "obs-browser"), { recursive: true });
  for (const f of ["Qt6Core.dll", "Qt6Gui.dll", "Qt6Widgets.dll", "obs-frontend-api.dll"]) cpSync(join(unpacked, "bin", "64bit", f), join(out, "bin", "64bit", f));
  // Recording/replay helper: libobs looks for it next to the app executable,
  // so development builds need a copy beside target/<profile>/rogue-studio.exe.
  for (const profile of ["debug", "release"]) {
    const dir = join(root, "target", profile);
    if (existsSync(dir)) cpSync(join(out, "bin", "64bit", "obs-ffmpeg-mux.exe"), join(dir, "obs-ffmpeg-mux.exe"));
  }
  console.log(`libobs runtime copied to ${out}`);
}

function extractMac() {
  // --from-app <OBS.app> copies from an app that is already unpacked (for
  // testing this step without a Mac).
  if (arg("--from-app")) return copyMacApp(join(resolve(arg("--from-app")), "Contents"));
  const mount = join(work, "mnt");
  mkdirSync(mount);
  execFileSync("hdiutil", ["attach", "-nobrowse", "-readonly", "-mountpoint", mount, archive], { stdio: "inherit" });
  try {
    copyMacApp(join(mount, "OBS.app", "Contents"));
  } finally {
    execFileSync("hdiutil", ["detach", mount], { stdio: "inherit" });
  }
}

function copyMacApp(app) {
  const out = join(root, "src-tauri", "obs-macos");
  rmSync(out, { recursive: true, force: true });
  // Mirrors OBS.app: Frameworks/, PlugIns/<name>.plugin, Resources/data/libobs.
  for (const fw of readdirSync(join(app, "Frameworks"))) {
    if (/^(obs-frontend-api|obs-scripting|libcef|Chromium Embedded Framework|obs-browser)/i.test(fw)) continue;
    cpSync(join(app, "Frameworks", fw), join(out, "Frameworks", fw), { recursive: true, verbatimSymlinks: true });
  }
  for (const name of PLUGINS.macos) {
    const bundle = join(app, "PlugIns", `${name}.plugin`);
    if (existsSync(bundle)) cpSync(bundle, join(out, "PlugIns", `${name}.plugin`), { recursive: true, verbatimSymlinks: true });
  }
  // libobs's own data (its shaders). Older OBS releases kept it in
  // Resources/data/libobs; OBS 30 keeps it inside libobs.framework.
  const data = join(out, "Resources", "data", "libobs");
  const legacy = join(app, "Resources", "data", "libobs");
  const framework = join(app, "Frameworks", "libobs.framework", "Versions", "A", "Resources");
  if (existsSync(legacy)) {
    cpSync(legacy, data, { recursive: true });
  } else if (existsSync(join(framework, "default.effect"))) {
    mkdirSync(data, { recursive: true });
    for (const f of readdirSync(framework).filter((f) => f.endsWith(".effect"))) cpSync(join(framework, f), join(data, f));
  } else {
    throw new Error("libobs's data (default.effect) isn't in this OBS release where expected.");
  }
  // Recording/replay helper: libobs looks for it next to the app executable.
  cpSync(join(app, "MacOS", "obs-ffmpeg-mux"), join(out, "MacOS", "obs-ffmpeg-mux"));
  console.log(`libobs runtime copied to ${out}`);
}

try {
  if (!arg("--archive")) await download();
  await verify();
  platform === "windows" ? extractWindows() : extractMac();
} finally {
  rmSync(work, { recursive: true, force: true });
}

// Windows' own tar (bsdtar) unpacks zip files. Git Bash puts GNU tar first on
// PATH, which reads "C:" in a path as a remote host, so name it directly.
function windowsTar() {
  return join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe");
}
