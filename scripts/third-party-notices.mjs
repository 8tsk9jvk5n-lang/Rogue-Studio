#!/usr/bin/env node
// Writes THIRD-PARTY-NOTICES.md: every Rust crate and npm package that is
// built into Rogue Studio, plus the runtimes bundled with installers, with
// their licences. Identical licence texts are printed once, with the list
// of packages that use them. The app shows this file under Settings › About.
//
//   node scripts/third-party-notices.mjs          # write the file
//   node scripts/third-party-notices.mjs --check  # fail if it is out of date

import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const OUT = join(root, "THIRD-PARTY-NOTICES.md");
const LICENSE_FILE = /^(licen[sc]e|copying|notice|unlicense)([-_.].*)?$/i;

function licenseTexts(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((f) => LICENSE_FILE.test(f))
    .sort()
    .map((f) => readFileSync(join(dir, f), "utf8").replace(/\r\n/g, "\n").trim())
    .filter((t) => t.length > 0);
}

// ---------------------------------------------------------------- Rust
// Crates in the desktop app's graph for every target it ships on.
const meta = JSON.parse(execFileSync("cargo", ["metadata", "--format-version", "1", "--locked"], { cwd: root, maxBuffer: 1 << 28 }).toString());
const byId = new Map(meta.packages.map((p) => [p.id, p]));
const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
const desktop = meta.packages.find((p) => p.name === "rogue-studio-desktop");
const shipped = new Set();
const targets = /windows|macos|apple|darwin|linux|unix|x86_64|aarch64|not\(target_arch = "wasm32"\)|^$/;
const stack = [desktop.id];
while (stack.length) {
  const id = stack.pop();
  if (shipped.has(id)) continue;
  shipped.add(id);
  for (const dep of nodes.get(id)?.deps ?? []) {
    // Normal and build dependencies (not dev), for desktop targets.
    const kinds = dep.dep_kinds.filter((k) => k.kind !== "dev" && (k.target === null || targets.test(k.target) || !/wasm|android|ios|redox|fuchsia|haiku/.test(k.target)));
    if (kinds.length) stack.push(dep.pkg);
  }
}
const workspace = new Set(meta.workspace_members);
const crates = [...shipped]
  .filter((id) => !workspace.has(id))
  .map((id) => byId.get(id))
  .sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version))
  .map((p) => ({ name: p.name, version: p.version, license: p.license ?? (p.license_file ? "see text" : "unknown"), url: p.repository ?? p.homepage ?? `https://crates.io/crates/${p.name}`, texts: licenseTexts(dirname(p.manifest_path)) }));

// ---------------------------------------------------------------- npm
// Production dependencies (what ends up in the app's web UI), and what the
// Stream Deck plugin (streamdeck/) has built in.
const lock = JSON.parse(readFileSync(join(root, "package-lock.json"), "utf8"));
const npm = [];
const seen = new Set();
const pkgJson = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
const queue = [...Object.keys(pkgJson.dependencies ?? {}), "@elgato/streamdeck", "ws"].map((n) => `node_modules/${n}`);
while (queue.length) {
  const key = queue.shift();
  if (seen.has(key)) continue;
  seen.add(key);
  const entry = lock.packages[key];
  if (!entry) continue;
  const dir = join(root, key);
  const name = key.split("node_modules/").pop();
  npm.push({ name, version: entry.version, license: entry.license ?? "unknown", url: `https://www.npmjs.com/package/${name}`, texts: licenseTexts(dir) });
  for (const dep of Object.keys(entry.dependencies ?? {})) {
    const nested = `${key}/node_modules/${dep}`;
    queue.push(lock.packages[nested] ? nested : `node_modules/${dep}`);
  }
}
npm.sort((a, b) => a.name.localeCompare(b.name));

// ---------------------------------------------------------------- bundled runtimes
const runtimes = [
  ["libobs and OBS Studio plugins", "30.2.3", "GPL-2.0-or-later", "https://github.com/obsproject/obs-studio", "Loaded at run time; shipped from the official OBS release (scripts/fetch-obs.mjs)."],
  ["FFmpeg (in the OBS release)", "as shipped by OBS 30.2.3", "GPL-2.0-or-later (built with x264)", "https://ffmpeg.org", "Source: https://github.com/obsproject/obs-deps"],
  ["x264 (in the OBS release)", "as shipped by OBS 30.2.3", "GPL-2.0-or-later", "https://www.videolan.org/developers/x264.html", ""],
  ["obs-browser (Windows, in the OBS release)", "as shipped by OBS 30.2.3", "GPL-2.0-or-later", "https://github.com/obsproject/obs-browser", "Web pages in a scene."],
  ["Chromium Embedded Framework (Windows, with obs-browser)", "103.0.5060.134", "BSD-3-Clause; Chromium's own components have their own licences", "https://github.com/chromiumembedded/cef", "Copyright Marshall A. Greenblatt and Google Inc.; Chromium's credits: https://source.chromium.org/chromium/chromium/src/+/refs/tags/103.0.5060.134:LICENSE"],
  ["Qt 6 Core, Gui and Widgets (Windows, with obs-browser)", "as shipped by OBS 30.2.3", "LGPL-3.0-only or GPL-2.0-or-later", "https://code.qt.io/cgit/qt/qtbase.git", "Unchanged and loaded as separate libraries; source: https://github.com/obsproject/obs-deps"],
  ["Vosk speech recognition (libvosk, includes Kaldi)", "0.3.45 (macOS 0.3.44)", "Apache-2.0", "https://github.com/alphacep/vosk-api", "Shipped from the official PyPI packages (scripts/fetch-voice.mjs)."],
  ["Vosk language models", "small models", "Apache-2.0", "https://alphacephei.com/vosk/models", "Downloaded by the user in the app; not part of the installer."],
  ["MinGW-w64 runtime DLLs (Windows, with Vosk)", "", "GPL-3.0 with GCC Runtime Library Exception; winpthreads MIT/ZPL", "https://www.mingw-w64.org", ""],
  ["QuickJS-ng (plugin engine, via rquickjs)", "", "MIT", "https://github.com/quickjs-ng/quickjs", ""],
  ["Inter typeface (overlay text)", "4.x", "OFL-1.1", "https://github.com/rsms/inter", ""],
];
const ofl = readFileSync(join(root, "crates/rogue-studio-overlay/fonts/OFL.txt"), "utf8").replace(/\r\n/g, "\n").trim();

// ---------------------------------------------------------------- output
const groups = new Map();
const missing = [];
for (const [kind, list] of [["crate", crates], ["npm", npm]]) {
  for (const p of list) {
    if (p.texts.length === 0) {
      missing.push(p);
      continue;
    }
    for (const t of p.texts) {
      const h = createHash("sha256").update(t).digest("hex");
      if (!groups.has(h)) groups.set(h, { text: t, users: [] });
      groups.get(h).users.push(`${p.name} ${p.version}${kind === "npm" ? " (npm)" : ""}`);
    }
  }
}
const lines = [];
lines.push("# Third-party notices", "");
lines.push("Rogue Studio is free software under the GNU General Public License, version 2 or later; builds that include the Vosk speech library are distributed under version 3 (see LICENSE and docs/adr/0011-voice-commands.md). Its source code is available where you got the app.", "");
lines.push("It includes the components below. Generated by `npm run notices`; do not edit by hand.", "");
lines.push("## Bundled runtimes", "", "| Component | Version | Licence | Source |", "|---|---|---|---|");
for (const [name, v, lic, url, note] of runtimes) lines.push(`| ${name} | ${v} | ${lic} | ${url}${note ? ` — ${note}` : ""} |`);
lines.push("", `## Rust crates (${crates.length})`, "", "| Crate | Version | Licence |", "|---|---|---|");
for (const c of crates) lines.push(`| [${c.name}](${c.url}) | ${c.version} | ${c.license} |`);
lines.push("", `## npm packages (${npm.length})`, "", "| Package | Version | Licence |", "|---|---|---|");
for (const p of npm) lines.push(`| [${p.name}](${p.url}) | ${p.version} | ${p.license} |`);
lines.push("", "## Licence texts", "");
lines.push("### SIL Open Font License 1.1", "", "Used by: Inter typeface", "", "```", ofl, "```", "");
const sorted = [...groups.values()].sort((a, b) => b.users.length - a.users.length);
sorted.forEach((g, i) => {
  const users = g.users.sort();
  lines.push(`### Text ${i + 1}`, "", `Used by: ${users.join(", ")}`, "", "```", g.text.replace(/```/g, "'''"), "```", "");
});
if (missing.length) {
  lines.push("### Packages without a licence file", "", "These declare their licence in their metadata only; the standard text of that licence applies.", "");
  for (const p of missing) lines.push(`- ${p.name} ${p.version}: ${p.license}`);
  lines.push("");
}
const out = lines.join("\n");

if (process.argv.includes("--check")) {
  // Windows checkouts may convert line endings.
  const current = existsSync(OUT) ? readFileSync(OUT, "utf8").replace(/\r\n/g, "\n") : "";
  if (current !== out) {
    console.error("THIRD-PARTY-NOTICES.md is out of date: run npm run notices");
    process.exit(1);
  }
  console.log("THIRD-PARTY-NOTICES.md is up to date.");
} else {
  writeFileSync(OUT, out);
  console.log(`Wrote ${OUT}: ${crates.length} crates, ${npm.length} npm packages, ${groups.size} licence texts, ${missing.length} without a file.`);
}
