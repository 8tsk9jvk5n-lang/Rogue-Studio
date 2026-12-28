#!/usr/bin/env node
// Runs the end-to-end tests against a built Rogue Studio, through
// tauri-driver (WebDriver for Tauri apps).
//
//   npx tauri build --debug --no-bundle      # an app with the UI built in
//   cargo install tauri-driver --locked
//   npm run e2e
//
// Linux needs WebKitWebDriver (package webkit2gtk-driver) and a display;
// Windows needs msedgedriver matching the installed Edge (GitHub's Windows
// runners have it; set EDGEWEBDRIVER to its folder, or put it on PATH).
// macOS has no WebDriver for its webview, so the tests can't run there.
//
// Each run uses a new, empty data folder (ROGUE_STUDIO_DATA_DIR), so it
// starts from the first-run setup and leaves the computer's own Rogue Studio
// data alone.

import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { createConnection } from "node:net";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const exe = process.platform === "win32" ? ".exe" : "";
const app = process.env.ROGUE_E2E_APP ?? join(root, "target", "debug", `rogue-studio-desktop${exe}`);
if (process.platform === "darwin") {
  console.log("End-to-end tests can't run on macOS (no WebDriver for its webview).");
  process.exit(0);
}
if (!existsSync(app)) {
  console.error(`No app at ${app}. Build it with: npx tauri build --debug --no-bundle`);
  process.exit(1);
}

const dataDir = mkdtempSync(join(tmpdir(), "rogue-e2e-"));
const port = 4444;
const driverArgs = ["--port", String(port)];
if (process.platform === "win32") {
  const folder = process.env.EDGEWEBDRIVER;
  if (folder) driverArgs.push("--native-driver", join(folder, "msedgedriver.exe"));
}
const driverBin = process.env.TAURI_DRIVER ?? "tauri-driver";
const driver = spawn(driverBin, driverArgs, {
  stdio: ["ignore", "inherit", "inherit"],
  env: { ...process.env, ROGUE_STUDIO_DATA_DIR: dataDir },
});
driver.on("error", (e) => {
  console.error(`Couldn't start ${driverBin}: ${e.message}. Install it with: cargo install tauri-driver --locked`);
  process.exit(1);
});

function waitForPort(p, ms) {
  const until = Date.now() + ms;
  return new Promise((ok, fail) => {
    const tryOnce = () => {
      const s = createConnection(p, "127.0.0.1");
      s.once("connect", () => {
        s.end();
        ok();
      });
      s.once("error", () => {
        if (Date.now() > until) fail(new Error("tauri-driver didn't start"));
        else setTimeout(tryOnce, 200);
      });
    };
    tryOnce();
  });
}

let code = 1;
try {
  await waitForPort(port, 20_000);
  const tests = spawn(process.execPath, ["--test", "--test-concurrency=1", join(root, "e2e", "smoke.test.mjs")], {
    stdio: "inherit",
    env: { ...process.env, ROGUE_E2E_APP: app, ROGUE_E2E_PORT: String(port), ROGUE_E2E_DATA_DIR: dataDir },
  });
  code = await new Promise((ok) => tests.on("exit", (c) => ok(c ?? 1)));
} catch (e) {
  console.error(e.message);
} finally {
  driver.kill();
  // The app may still hold files for a moment on Windows.
  setTimeout(() => {
    try {
      if (!process.env.ROGUE_E2E_KEEP) rmSync(dataDir, { recursive: true, force: true });
    } catch {
      /* left for the OS to clean */
    }
    process.exit(code);
  }, 1500);
}
