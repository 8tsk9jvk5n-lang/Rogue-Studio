#!/usr/bin/env node
// Puts a signed Windows installer on this version's draft release: used by
// the release workflow when Windows signing goes through SignPath, where the
// installer is signed after it is built, so tauri-action can't upload it.
//
//   node scripts/windows-release.mjs "<path to setup.exe>"
//
// Finds the release of this version (draft or not) or makes a draft, replaces
// the installer (and its update signature, <file>.sig, if there is one), and
// adds Windows to latest.json when there is a signature. Uses GITHUB_TOKEN,
// GITHUB_REPOSITORY, GITHUB_API_URL and GITHUB_SHA from GitHub Actions.

import { existsSync, readFileSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const installer = process.argv[2];
if (!installer || !existsSync(installer)) {
  console.error("Give the path of the installer to upload.");
  process.exit(1);
}
const token = process.env.GITHUB_TOKEN;
const repo = process.env.GITHUB_REPOSITORY;
const api = (process.env.GITHUB_API_URL ?? "https://api.github.com").replace(/\/$/, "");
if (!token || !repo) {
  console.error("GITHUB_TOKEN and GITHUB_REPOSITORY are needed.");
  process.exit(1);
}
const version = JSON.parse(readFileSync(join(root, "src-tauri", "tauri.conf.json"), "utf8")).version;
const tag = `v${version}`;
const body = process.env.RELEASE_BODY ?? "Choose your computer below to download and install this version.";

const headers = { Authorization: `Bearer ${token}`, Accept: "application/vnd.github+json", "X-GitHub-Api-Version": "2022-11-28" };

async function gh(method, url, data, extra = {}) {
  const res = await fetch(url.startsWith("http") ? url : `${api}${url}`, {
    method,
    headers: { ...headers, ...(data && !(data instanceof Uint8Array) ? { "Content-Type": "application/json" } : {}), ...extra },
    body: data === undefined ? undefined : data instanceof Uint8Array ? data : JSON.stringify(data),
  });
  if (!res.ok) throw new Error(`${method} ${url}: HTTP ${res.status} ${await res.text()}`);
  return res.status === 204 ? null : res;
}
const json = async (method, url, data) => (await gh(method, url, data)).json();

// GitHub turns spaces in asset names into dots; do it here so names match.
const assetName = (file) => basename(file).replace(/ /g, ".");

async function findRelease() {
  for (let page = 1; page <= 10; page++) {
    const list = await json("GET", `/repos/${repo}/releases?per_page=100&page=${page}`);
    const hit = list.find((r) => r.tag_name === tag);
    if (hit || list.length < 100) return hit ?? null;
  }
  return null;
}

async function upload(release, name, bytes, type) {
  for (const a of release.assets ?? []) {
    if (a.name === name) await gh("DELETE", `/repos/${repo}/releases/assets/${a.id}`);
  }
  const url = release.upload_url.replace(/\{.*\}$/, "") + `?name=${encodeURIComponent(name)}`;
  const asset = await (await gh("POST", url, bytes, { "Content-Type": type })).json();
  console.log(`Uploaded ${asset.name}`);
  return asset;
}

let release = await findRelease();
if (!release) {
  release = await json("POST", `/repos/${repo}/releases`, {
    tag_name: tag,
    name: `Rogue Studio ${version}`,
    body,
    draft: true,
    target_commitish: process.env.GITHUB_SHA,
  });
  console.log(`Made the draft release ${tag}.`);
}

const setup = await upload(release, assetName(installer), new Uint8Array(readFileSync(installer)), "application/octet-stream");
const sigFile = `${installer}.sig`;
if (existsSync(sigFile)) {
  const signature = readFileSync(sigFile, "utf8").trim();
  await upload(release, assetName(sigFile), new Uint8Array(readFileSync(sigFile)), "application/octet-stream");
  // Another platform may have changed latest.json meanwhile: read it fresh.
  release = await json("GET", `/repos/${repo}/releases/${release.id}`);
  const existing = release.assets.find((a) => a.name === "latest.json");
  let latest = { version, notes: body, pub_date: new Date().toISOString(), platforms: {} };
  if (existing) {
    const res = await gh("GET", `/repos/${repo}/releases/assets/${existing.id}`, undefined, { Accept: "application/octet-stream" });
    latest = { ...latest, ...JSON.parse(await res.text()) };
    latest.platforms ??= {};
  }
  const entry = { signature, url: setup.browser_download_url };
  latest.platforms["windows-x86_64"] = entry;
  latest.platforms["windows-x86_64-nsis"] = entry;
  await upload(release, "latest.json", new TextEncoder().encode(`${JSON.stringify(latest, null, 2)}\n`), "application/json");
}
console.log(`Done: ${release.html_url}`);
