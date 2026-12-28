#!/usr/bin/env node
// Sets the app version everywhere it appears: npm run set-version 0.2.0
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

const v = process.argv[2];
if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(v ?? "")) {
  console.error("Usage: npm run set-version 1.2.3");
  process.exit(1);
}
const root = resolve(import.meta.dirname, "..");
const json = (f, edit) => {
  const p = join(root, f);
  const d = JSON.parse(readFileSync(p, "utf8"));
  edit(d);
  writeFileSync(p, JSON.stringify(d, null, 2) + "\n");
};
json("package.json", (d) => (d.version = v));
json("src-tauri/tauri.conf.json", (d) => (d.version = v));
const cargo = join(root, "src-tauri/Cargo.toml");
writeFileSync(cargo, readFileSync(cargo, "utf8").replace(/^version = ".*"$/m, `version = "${v}"`));
const deck = join(root, "streamdeck/app.roguestudio.desktop.sdPlugin/manifest.json");
writeFileSync(deck, readFileSync(deck, "utf8").replace(/"Version": "\d+\.\d+\.\d+\.\d+"/, `"Version": "${v.split("-")[0]}.0"`));
execFileSync(process.execPath, [join(root, "streamdeck/build.mjs")], { stdio: "inherit" });
console.log(`Version set to ${v}. Commit, then tag v${v} to build a release.`);
