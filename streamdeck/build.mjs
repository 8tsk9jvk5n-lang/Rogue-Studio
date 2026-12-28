#!/usr/bin/env node
// Builds the Stream Deck plugin: bundles the code, draws the icons, checks it
// with Elgato's own validator and packs the installable file that Rogue
// Studio ships (streamdeck/release/). `npm run streamdeck`.

import { execFileSync } from "node:child_process";
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { build } from "vite";
import { ICONS, key } from "./src/draw.js";

const here = resolve(import.meta.dirname);
const root = resolve(here, "..");
const plugin = join(here, "app.roguestudio.desktop.sdPlugin");
const release = join(here, "release");

// The app's version, as the four numbers Elgato asks for.
const { version } = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
const manifestPath = join(plugin, "manifest.json");
const manifest = readFileSync(manifestPath, "utf8");
const next = manifest.replace(/"Version": "\d+\.\d+\.\d+\.\d+"/, `"Version": "${version.split(/[-+]/)[0]}.0"`);
if (next !== manifest) writeFileSync(manifestPath, next);

rmSync(join(plugin, "bin"), { recursive: true, force: true });
await build({
  configFile: false,
  root: here,
  logLevel: "warn",
  ssr: { noExternal: true },
  build: { ssr: join(here, "src/plugin.js"), outDir: join(plugin, "bin"), emptyOutDir: true, target: "node20", minify: false, rollupOptions: { output: { format: "es", entryFileNames: "plugin.js", inlineDynamicImports: true } } },
});
writeFileSync(join(plugin, "bin/package.json"), '{ "type": "module" }\n');

const icon = (body, size) => `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 48 48" color="#ffffff">${body}</svg>\n`;
const img = (n) => join(plugin, "imgs", n);
mkdirSync(join(plugin, "imgs"), { recursive: true });
for (const [name, body] of Object.entries({ golive: ICONS.golive, record: ICONS.record, scene: ICONS.scene, workflow: ICONS.workflow, mute: ICONS.mic, variable: ICONS.variable, replay: ICONS.replay, heartrate: ICONS.heart })) writeFileSync(img(`${name}.svg`), icon(body, 20));
writeFileSync(img("category.svg"), icon(ICONS.golive, 28));
writeFileSync(img("key.svg"), key({}));

mkdirSync(release, { recursive: true });
cpSync(join(root, "LICENSE"), join(plugin, "LICENSE"));
const cli = join(root, "node_modules/@elgato/cli/bin/streamdeck.mjs");
execFileSync(process.execPath, [cli, "pack", plugin, "--output", release, "--force", "--no-update-check"], { stdio: "inherit" });
