// End-to-end smoke tests: the real app, its real backend and database,
// driven through the window like a person would. Started by e2e/run.mjs.
//
// ROGUE_E2E_ENGINE_OPTIONAL=1 reports a media engine that can't start (for
// example a CI machine without a usable graphics adapter) as a warning
// instead of a failure.

import assert from "node:assert/strict";
import { mkdirSync, readFileSync } from "node:fs";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { remote } from "webdriverio";

const app = process.env.ROGUE_E2E_APP;
const port = Number(process.env.ROGUE_E2E_PORT ?? 4444);
const version = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8")).version;
const SECTIONS = ["Overview", "Studio", "Destinations", "Bot & Commands", "Overlays", "Audio", "Recordings", "Automation", "Analytics", "Integrations", "Plugins", "Settings"];
const WAIT = 30_000;

let browser = null;

async function open() {
  browser = await remote({
    hostname: "127.0.0.1",
    port,
    logLevel: "warn",
    connectionRetryTimeout: 120_000,
    capabilities: { "tauri:options": { application: app } },
  });
}

async function close() {
  if (browser) await browser.deleteSession().catch(() => {});
  browser = null;
  // Let the app write its last state and exit before it's started again.
  await new Promise((r) => setTimeout(r, 2000));
}

after(close);

/** A test that saves a screenshot when it fails. */
function step(name, fn) {
  test(name, async () => {
    try {
      await fn();
    } catch (e) {
      if (browser) await snapshot(name);
      throw e;
    }
  });
}

const lit = (s) => (s.includes('"') ? `concat("${s.split('"').join(`", '"', "`)}")` : `"${s}"`);
/** An element whose own visible text is exactly `text`. */
const text = (tag, t) => browser.$(`//${tag}[normalize-space()=${lit(t)}]`);
const button = (t) => text("button", t);

/** Saves what the window shows (e2e/artifacts, uploaded by CI). */
async function snapshot(name) {
  try {
    const dir = new URL("./artifacts/", import.meta.url);
    mkdirSync(dir, { recursive: true });
    await browser.saveScreenshot(fileURLToPath(new URL(`${name.replace(/[^a-z0-9]+/gi, "-")}.png`, dir)));
  } catch {
    /* best effort */
  }
}

async function click(el) {
  await el.waitForExist({ timeout: WAIT });
  await el.scrollIntoView({ block: "center" }).catch(() => {});
  await el.waitForClickable({ timeout: WAIT });
  await el.click();
}

/** Whether any element matching the XPath is visible. */
async function anyVisible(xpath) {
  for (const el of await browser.$$(xpath)) {
    if (await el.isDisplayed()) return true;
  }
  return false;
}

async function waitVisible(xpath, msg) {
  await browser.waitUntil(() => anyVisible(xpath), { timeout: WAIT, timeoutMsg: msg });
}

/** Waits for some visible element whose own text is exactly `t`. */
const seeText = (t, msg) => waitVisible(`//*[normalize-space(text())=${lit(t)}]`, msg ?? `"${t}" not shown`);

/** Clicks the first visible element (in page order) whose own text is `t`. */
async function clickText(t) {
  await seeText(t);
  for (const el of await browser.$$(`//*[normalize-space(text())=${lit(t)}]`)) {
    if (await el.isDisplayed()) {
      await el.scrollIntoView({ block: "center" }).catch(() => {});
      await el.click();
      return;
    }
  }
}

async function seeHeading(name) {
  await text("h1", name).waitForDisplayed({ timeout: WAIT, timeoutMsg: `no "${name}" heading` });
}

async function go(section) {
  await click(browser.$(`//nav[@aria-label="Main"]//button[.//*[normalize-space()=${lit(section)}] or normalize-space()=${lit(section)}]`));
  await seeHeading(section);
}

async function noCrashScreen() {
  const body = await browser.$("body").getText();
  assert.ok(!/Something went wrong/i.test(body), "an error screen is showing");
}

step("first start: guided setup ends in the main window", async () => {
  await open();
  await text("h2", "Your stream. Your studio. Your rules.").waitForDisplayed({ timeout: 60_000 });
  await click(button("Get started"));
  await click(browser.$('//*[@aria-label="Experience"]//*[@role="radio"][1]'));
  await click(button("Continue"));
  const name = browser.$("#ob-name");
  await name.waitForDisplayed({ timeout: WAIT });
  await name.setValue("E2E stream");
  await click(button("Continue"));
  // The keychain check uses the real system keychain.
  await click(button("Check"));
  await button("Check again").waitForDisplayed({ timeout: WAIT });
  const next = browser.$('//button[starts-with(normalize-space(), "Continue")]');
  await click(next);
  await text("h2", "You're set up").waitForDisplayed({ timeout: WAIT });
  await click(button("Open Rogue Studio"));
  await seeHeading("Overview");
});

step("the media engine starts", async () => {
  const starting = browser.$('//*[normalize-space()="Engine starting…"]');
  await starting.waitForDisplayed({ reverse: true, timeout: 60_000 }).catch(() => {});
  const failed = await browser.$('//*[normalize-space()="No media engine"]').isDisplayed().catch(() => false);
  if (failed) {
    const msg = "The media engine (libobs) didn't start on this machine.";
    if (process.env.ROGUE_E2E_ENGINE_OPTIONAL === "1") {
      console.log(process.env.GITHUB_ACTIONS ? `::warning::${msg}` : `warning: ${msg}`);
      return;
    }
    assert.fail(msg);
  }
  assert.ok(await anyVisible('//header//*[contains(text(), "libobs")]'), "the engine badge names libobs");
});

step("every section opens", async () => {
  for (const s of SECTIONS) {
    await go(s);
    await noCrashScreen();
  }
});

step("About shows this version and the licence", async () => {
  await go("Settings");
  await click(browser.$('//*[@role="tab"][normalize-space()="About"]'));
  await waitVisible(`//*[@role="tabpanel"]//*[contains(text(), ${lit(version)})]`, `version ${version} not shown`);
  assert.ok(await anyVisible('//*[@role="tabpanel"]//*[contains(text(), "GPL")]'), "licence shown");
});

step("a workflow runs and sets a variable", async () => {
  await go("Automation");
  await click(button("New workflow"));
  await click(browser.$('//*[@role="dialog"]//label[.//span[normalize-space()="Voice death counter"]]'));
  await click(browser.$('//*[@role="dialog"]//button[normalize-space()="Create"]'));
  // It may go away while it's being looked at: then look again.
  await browser.waitUntil(() => anyVisible('//*[@role="dialog"]').then((open) => !open, () => false), { timeout: WAIT, timeoutMsg: "the dialog stays open" });
  await clickText("Voice: reset deaths");
  await click(button("Run now"));
  await waitVisible('//ol[@aria-label="Automation runs"]//*[normalize-space(text())="Done"]', "the run didn't finish");
  await waitVisible('//ul[@aria-label="Variables"]//code[normalize-space(.)="deaths = 0"]', "variable not set");
});

step("after a restart: no setup, and the workflow, run log and variable are kept", async () => {
  await close();
  await open();
  // The app reopens on the section it was closed on.
  await browser.$('//nav[@aria-label="Main"]').waitForDisplayed({ timeout: 60_000 });
  assert.equal(await anyVisible('//button[normalize-space()="Get started"]'), false, "setup shown again");
  await go("Automation");
  await clickText("Voice: reset deaths");
  await waitVisible('//ul[@aria-label="Variables"]//code[normalize-space(.)="deaths = 0"]', "the variable wasn't kept");
  await waitVisible('//ol[@aria-label="Automation runs"]//*[normalize-space(text())="Done"]', "the run log wasn't kept");
  await noCrashScreen();
});
