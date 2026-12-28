#!/usr/bin/env node
// Writes the installer type into a built program, the way `tauri bundle`
// does while it makes the installer (the updater reads it). Done before the
// program is code-signed, so that `tauri bundle` finds nothing left to change
// and the signature stays valid.
//
//   node scripts/bundle-type.mjs <program.exe> nsis
//
// The marker is the same length before and after, so nothing else moves.

import { readFileSync, writeFileSync } from "node:fs";

const TYPES = { nsis: "NSS", msi: "MSI", deb: "DEB", rpm: "RPM", appimage: "APP", app: "APP", pacman: "PAC" };
const [file, type] = process.argv.slice(2);
const code = TYPES[type];
if (!file || !code) {
  console.error(`Usage: node scripts/bundle-type.mjs <program> <${Object.keys(TYPES).join("|")}>`);
  process.exit(1);
}
const unknown = Buffer.from("__TAURI_BUNDLE_TYPE_VAR_UNK");
const wanted = Buffer.from(`__TAURI_BUNDLE_TYPE_VAR_${code}`);
const bytes = readFileSync(file);
const at = bytes.indexOf(unknown);
if (at < 0) {
  if (bytes.includes(wanted)) {
    console.log(`${file} is already marked as ${type}.`);
    process.exit(0);
  }
  console.error(`${file} has no bundle type marker; was it built by Tauri 2?`);
  process.exit(1);
}
if (bytes.indexOf(unknown, at + 1) >= 0) {
  console.error(`${file} has more than one bundle type marker; leaving it alone.`);
  process.exit(1);
}
wanted.copy(bytes, at);
writeFileSync(file, bytes);
console.log(`${file} marked as ${type}.`);
