// The online backups in the real program, against a real Rogue ID and the
// real service. Not part of `npm run e2e`: it needs both of those running, and
// something that signs in with the address the program opens.
//
//   ROGUE_E2E_ONLINE_BROWSER=<command> node e2e/online.mjs
//
// tauri-driver has to be running with ROGUE_ID_TEST_URL,
// ROGUE_STUDIO_ONLINE_TEST_URL and an empty ROGUE_STUDIO_DATA_DIR. The command
// is run once the program waits for the browser. With ROGUE_E2E_ONLINE_AHEAD, the
// title of something that's coming up for this person, it has to switch on
// "What's coming up" too, and Overview has to show it.

import assert from "node:assert/strict";
import { execSync } from "node:child_process";
import { mkdirSync } from "node:fs";
import { remote } from "webdriverio";

const shots = new URL("./artifacts/", import.meta.url).pathname;
mkdirSync(shots, { recursive: true });
const open = () =>
  remote({ hostname: "127.0.0.1", port: 4444, logLevel: "error", capabilities: { "tauri:options": { application: process.env.ROGUE_E2E_APP } } });
let b = await open();
const button = (t) => b.$(`//button[normalize-space()="${t}"]`);
/** Straight to the program's own side. */
const ask = (command, args = {}) => b.execute((c, a) => window.__TAURI_INTERNALS__.invoke(c, a).then((r) => JSON.stringify(r)), command, args);
const sees = (t, ms = 20_000) => b.$(`//*[contains(normalize-space(text()),"${t}")]`).waitForExist({ timeout: ms, timeoutMsg: `never saw: ${t}` });
const backupTab = async () => {
  await b.$(`//nav//button[contains(.,"Settings")]`).waitForExist({ timeout: 30_000 });
  await b.$(`//nav//button[contains(.,"Settings")]`).click();
  await b.$(`//button[@role="tab"][normalize-space()="Backup"]`).click();
  await sees("Backup in a file");
};
try {
  // Past the first-run setup.
  await b.waitUntil(async () => (await b.$("body").getText()).length > 50, { timeout: 30_000 });
  await ask("update_app_settings", { patch: { onboardingCompleted: true } });
  await b.refresh();
  await backupTab();
  await button("Sign in with Rogue ID").click();
  await sees("Waiting for your browser");
  await new Promise((r) => setTimeout(r, 1000));
  execSync(process.env.ROGUE_E2E_ONLINE_BROWSER, { stdio: "inherit" });
  await sees("Signed in as");
  await sees("No online backups yet.");
  const ahead = process.env.ROGUE_E2E_ONLINE_AHEAD;
  if (ahead) {
    await b.$(`//nav//button[contains(.,"Overview")]`).click();
    await sees(ahead);
    // The page never gets the address, only this side of the program does.
    const { on, items } = JSON.parse(await ask("coming_up"));
    assert.ok(on && items.some((i) => i.title === ahead));
    assert.doesNotMatch(JSON.stringify(items), /https?:/);
    await assert.rejects(ask("open_coming_up", { id: "not-in-the-list" }));
    await b.saveScreenshot(`${shots}coming-up.png`);
    await backupTab();
    await sees("Signed in as");
  }
  await button("Back up now").click();
  await sees("Saved online.");
  // Something changes, and the backup brings back how it was.
  const scenes = () => ask("get_scenes");
  const before = JSON.parse(await scenes());
  await ask("create_scene", { name: "Made afterwards" });
  assert.match(await scenes(), /Made afterwards/);
  await b.saveScreenshot(`${shots}online.png`);
  await b.$(`//ul[@aria-label="Online backups"]//button[contains(.,"Put back")]`).click();
  await b.$(`//div[@role="dialog"]`).waitForExist();
  await b.saveScreenshot(`${shots}put-back.png`);
  await button("Put back and restart").click();
  // The program starts again by itself; this window's session ends with it.
  await new Promise((r) => setTimeout(r, 4000));
  await b.deleteSession().catch(() => {});
  execSync("pkill -x rogue-studio-de || true");
  await new Promise((r) => setTimeout(r, 1500));
  b = await open();
  await backupTab();
  await sees("Signed in as");
  const after = JSON.parse(await scenes());
  assert.doesNotMatch(JSON.stringify(after), /Made afterwards/);
  assert.deepEqual(after.collections ?? after, before.collections ?? before);
  await button("Sign out").waitForEnabled({ timeout: 20_000 });
  await button("Sign out").click();
  await b.$(`//button[normalize-space()="Sign in with Rogue ID"]`).waitForExist({ timeout: 10_000 });
  console.log("online backups in the program: ok");
} catch (e) {
  await b.saveScreenshot(`${shots}failed.png`).catch(() => {});
  throw e;
} finally {
  await b.deleteSession().catch(() => {});
}
