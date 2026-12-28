#!/usr/bin/env node
// Downloads the Vosk speech-recognition library (Apache-2.0) for this
// platform from its official PyPI packages, verifies the pinned SHA-256,
// and copies the library into src-tauri/voice/ (Windows, Linux) or
// src-tauri/voice-macos/ (macOS, bundled into Contents/Frameworks).
//
//   node scripts/fetch-voice.mjs                    # this platform
//   node scripts/fetch-voice.mjs --platform windows # test the Windows extraction elsewhere
//
// Voice models (one per language, ~40 MB) are not bundled: Rogue Studio
// downloads the one you choose, with a pinned checksum, from Settings.

import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const PYPI = "https://files.pythonhosted.org/packages";
const WHEELS = {
  windows: {
    url: `${PYPI}/c0/4c/deb0861f7da9696f8a255f1731bb73e9412cca29c4b3888a3fcb2a930a59/vosk-0.3.45-py3-none-win_amd64.whl`,
    sha256: "6994ddc68556c7e5730c3b6f6bad13320e3519b13ce3ed2aa25a86724e7c10ac",
    // libvosk.dll and the MinGW runtime it needs (GCC runtime library exception).
    files: { "libvosk.dll": "libvosk.dll", "libstdc++-6.dll": "libstdc++-6.dll", "libgcc_s_seh-1.dll": "libgcc_s_seh-1.dll", "libwinpthread-1.dll": "libwinpthread-1.dll" },
    out: "voice",
  },
  macos: {
    // 0.3.44 is the newest release with a macOS build (universal: Apple silicon and Intel).
    url: `${PYPI}/44/19/5e8299237bc2005c3d155d3b48adba6fd6484465ad5c970302fc1d37947d/vosk-0.3.44-py3-none-macosx_10_6_universal2.whl`,
    sha256: "029d0b3d6a5cff874c575b8a5814a4cccfb37608cff52e846c02a8c67a882801",
    files: { "libvosk.dyld": "libvosk.dylib" },
    out: "voice-macos",
  },
  linux: {
    url: `${PYPI}/fc/ca/83398cfcd557360a3d7b2d732aee1c5f6999f68618d1645f38d53e14c9ff/vosk-0.3.45-py3-none-manylinux_2_12_x86_64.manylinux2010_x86_64.whl`,
    sha256: "25e025093c4399d7278f543568ed8cc5460ac3a4bf48c23673ace1e25d26619f",
    files: { "libvosk.so": "libvosk.so" },
    out: "voice",
  },
};

const root = resolve(import.meta.dirname, "..");
const arg = (name) => {
  const i = process.argv.indexOf(name);
  return i > 0 ? process.argv[i + 1] : undefined;
};
const platform = arg("--platform") ?? (process.platform === "win32" ? "windows" : process.platform === "darwin" ? "macos" : "linux");
const wheel = WHEELS[platform];
if (!wheel) {
  console.error(`No Vosk build for ${platform}.`);
  process.exit(1);
}

const work = mkdtempSync(join(tmpdir(), "rogue-voice-"));
try {
  const file = arg("--archive") ? resolve(arg("--archive")) : join(work, "vosk.whl");
  if (!arg("--archive")) {
    console.log(`Downloading ${wheel.url}`);
    const res = await fetch(wheel.url);
    if (!res.ok) throw new Error(`Download failed: HTTP ${res.status}`);
    writeFileSync(file, Buffer.from(await res.arrayBuffer()));
  }
  const got = createHash("sha256").update(readFileSync(file)).digest("hex");
  if (got !== wheel.sha256) throw new Error(`Checksum mismatch: expected ${wheel.sha256}, got ${got}`);
  console.log("Checksum verified.");
  const unpacked = join(work, "wheel");
  mkdirSync(unpacked);
  // A wheel is a zip file; bsdtar ships with Windows 10+.
  if (process.platform === "win32") execFileSync(windowsTar(), ["-xf", file, "-C", unpacked], { stdio: "inherit" });
  else execFileSync("unzip", ["-q", file, "-d", unpacked], { stdio: "inherit" });
  const out = join(root, "src-tauri", wheel.out);
  rmSync(out, { recursive: true, force: true });
  mkdirSync(out, { recursive: true });
  for (const [from, to] of Object.entries(wheel.files)) {
    const src = join(unpacked, "vosk", from);
    if (!existsSync(src)) throw new Error(`${from} is missing from the package`);
    cpSync(src, join(out, to));
  }
  // The package's library is unsigned, and macOS won't sign an app that
  // holds unsigned code, even with an ad-hoc signature. Give it an ad-hoc one
  // (releases signed with a Developer ID re-sign it: docs/RELEASING.md).
  if (process.platform === "darwin" && platform === "macos") {
    for (const to of Object.values(wheel.files)) {
      execFileSync("codesign", ["--force", "--sign", "-", join(out, to)], { stdio: "inherit" });
    }
  }
  writeFileSync(
    join(out, "LICENSE-vosk.txt"),
    "Vosk speech recognition (https://alphacephei.com/vosk), Apache License 2.0.\n" +
      (platform === "windows" ? "The MinGW runtime DLLs are GPL-3.0 with the GCC Runtime Library Exception (libstdc++, libgcc) and MIT/ZPL (winpthreads).\n" : ""),
  );
  console.log(`Vosk copied to ${out}`);
} finally {
  rmSync(work, { recursive: true, force: true });
}

// Windows' own tar (bsdtar) unpacks zip files. Git Bash puts GNU tar first on
// PATH, which reads "C:" in a path as a remote host, so name it directly.
function windowsTar() {
  return join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe");
}
