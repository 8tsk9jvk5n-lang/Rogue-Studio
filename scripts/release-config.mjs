#!/usr/bin/env node
// Prints a Tauri config overlay for release builds, from environment
// variables (GitHub secrets). Only what's configured is added, so a fork
// without any secrets still builds (unsigned, without self-update).
//
//   UPDATER_PUBKEY                  public half of the update signing key (tauri signer generate)
//   UPDATE_URL                      where latest.json lives (default: this repo's latest GitHub release)
//   WINDOWS_CERTIFICATE_THUMBPRINT  a code-signing certificate imported into the runner's store
//   AZURE_SIGNING_ENDPOINT, AZURE_SIGNING_ACCOUNT, AZURE_SIGNING_PROFILE
//                                   Azure Trusted Signing (instead of a certificate)
//
// Usage: node scripts/release-config.mjs > release.conf.json

const env = process.env;
const conf = { bundle: { windows: {} }, plugins: {} };

if (env.UPDATER_PUBKEY) {
  const repo = env.GITHUB_REPOSITORY;
  const url = env.UPDATE_URL || (repo ? `https://github.com/${repo}/releases/latest/download/latest.json` : "");
  if (!url.startsWith("https://")) throw new Error("UPDATE_URL must be an https:// address (or run in GitHub Actions).");
  conf.bundle.createUpdaterArtifacts = true;
  conf.plugins.updater = { pubkey: env.UPDATER_PUBKEY.trim(), endpoints: [url], windows: { installMode: "passive" } };
}

if (env.WINDOWS_CERTIFICATE_THUMBPRINT) {
  Object.assign(conf.bundle.windows, { certificateThumbprint: env.WINDOWS_CERTIFICATE_THUMBPRINT, digestAlgorithm: "sha256", timestampUrl: "http://timestamp.digicert.com" });
} else if (env.AZURE_SIGNING_ENDPOINT && env.AZURE_SIGNING_ACCOUNT && env.AZURE_SIGNING_PROFILE) {
  conf.bundle.windows.signCommand = `trusted-signing-cli -e ${env.AZURE_SIGNING_ENDPOINT} -a ${env.AZURE_SIGNING_ACCOUNT} -c ${env.AZURE_SIGNING_PROFILE} -d "Rogue Studio" %1`;
}

// A Mac with Apple silicon opens nothing that isn't signed at all ("damaged"). Without a certificate it
// gets a signature without a name: then macOS asks, and System Settings > Privacy has "Open Anyway".
if (process.platform === "darwin" && !env.APPLE_SIGNING_IDENTITY) conf.bundle.macOS = { signingIdentity: "-" };

if (Object.keys(conf.bundle.windows).length === 0) delete conf.bundle.windows;
process.stdout.write(JSON.stringify(conf, null, 2) + "\n");
console.error(`Release config: updates ${conf.plugins.updater ? "on" : "off"}, Windows signing ${conf.bundle.windows ? "on" : "off"}.`);
