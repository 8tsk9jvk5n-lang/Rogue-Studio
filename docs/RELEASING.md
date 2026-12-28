# Releasing Rogue Studio

Releases are built by GitHub Actions (`.github/workflows/release.yml`) when
you push a version tag. Without any setup you get **unsigned** installers
that can't update themselves; each step below switches on one more thing.
Nothing here is required to build and use Rogue Studio yourself.

| What | Needs | Without it |
|---|---|---|
| Installers for Windows and macOS | nothing | — |
| Self-update | an update signing key (free) | users download new versions by hand |
| No "unknown publisher" warning on Windows | a code-signing certificate or Azure Trusted Signing (paid) | SmartScreen warns; users click "More info › Run anyway" |
| Opens normally on macOS | Apple Developer Program (paid) | It gets a signature without a name; macOS blocks it the first time, and System Settings › Privacy & Security has "Open Anyway" |

## 1. Make a release

```sh
npm run set-version 1.0.0      # package.json, tauri.conf.json, Cargo.toml
npm run notices                # refresh THIRD-PARTY-NOTICES.md if dependencies changed
git commit -am "Release 1.0.0"
git tag v1.0.0
git push && git push --tags
```

The workflow builds Windows (installer `.exe`), macOS Apple silicon and
macOS Intel (`.dmg`) and attaches them to a **draft** release on GitHub.
Without a tag it works too: GitHub › Actions › Release › Run workflow makes the draft of the version
that's in `package.json`. Try the installers, write the release notes, then press **Publish**. Only
published releases are offered to the app's updater.

## 2. Self-update (free)

Updates are signed with your own key; the app refuses any update that isn't.

1. On your computer: `npx tauri signer generate -w ~/.tauri/rogue-studio.key`
   (choose a password). Keep the private key safe and backed up: if you lose
   it, installed copies can't be updated any more.
2. In your GitHub repository › Settings › Secrets and variables › Actions:
   - secret `TAURI_SIGNING_PRIVATE_KEY`: the contents of `rogue-studio.key`
   - secret `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: its password
   - **variable** `UPDATER_PUBKEY`: the contents of `rogue-studio.key.pub`
3. The next release includes `latest.json`, and copies of the app from that
   release on check `https://github.com/<you>/<repo>/releases/latest/download/latest.json`
   (set the variable `UPDATE_URL` to use another https address).

In the app: Settings › Updates (automatic check at start can be turned off;
installing is refused while live or recording). Builds made without the key
say "Updates aren't set up in this build".

## 3. Windows signing (paid)

Choose one:

- **Azure Trusted Signing** (about 10 USD a month; needs identity
  verification). Create an account and a certificate profile, then add
  variables `AZURE_SIGNING_ENDPOINT` (e.g. `https://weu.codesigning.azure.net`),
  `AZURE_SIGNING_ACCOUNT`, `AZURE_SIGNING_PROFILE` and secrets
  `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`, `AZURE_TENANT_ID` (an app
  registration with the "Trusted Signing Certificate Profile Signer" role).
- **A code-signing certificate** (OV or EV) as a `.pfx`: add secrets
  `WINDOWS_CERTIFICATE` (the `.pfx` as base64: `base64 -w0 cert.pfx`),
  `WINDOWS_CERTIFICATE_PASSWORD` and `WINDOWS_CERTIFICATE_THUMBPRINT`.
  (EV certificates on hardware tokens can't be used from a cloud runner.)

SmartScreen may still warn for a new publisher until enough people have
installed signed copies.

## 4. macOS signing and notarization (paid)

1. Join the Apple Developer Program and create a **Developer ID Application**
   certificate. Export it from Keychain Access as `.p12`.
2. Create an app-specific password at appleid.apple.com.
3. Add secrets: `APPLE_CERTIFICATE` (`base64 -i cert.p12`),
   `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY` (e.g.
   `Developer ID Application: Your Name (TEAMID)`), `APPLE_ID`,
   `APPLE_PASSWORD` (the app-specific password), `APPLE_TEAM_ID`.

The Tauri bundler signs the app with the hardened runtime and
`src-tauri/macos/entitlements.plist` (camera, microphone, and loading
libobs's bundled plug-ins), then notarizes it. libobs and its plug-ins keep
OBS's own Developer ID signatures.

Not yet tried with a real certificate: Vosk's `libvosk.dylib` comes
unsigned and `fetch-voice` gives it an ad-hoc signature (enough for unsigned
builds). Notarization needs it signed with your Developer ID, so the first
signed release may need a step that re-signs that file with
`APPLE_SIGNING_IDENTITY` after the certificate is imported.

## 5. Integration keys (free, optional)

Some services give keys to an app, not to each user. Register Rogue Studio
once and your users only press "Sign in"; without this, each user has to
create a key of their own. In the repository's settings, add:

- Rogue ID and the online backups are in the workflow: id.rogueinfinite.com and
  backups.rogueinfinite.com. They're built in, so they can't change for a version
  that's out. A fork gets none; the variables `ROGUE_ID_URL` and
  `ROGUE_STUDIO_ONLINE_URL` (both) set others
- variable `ROGUE_PULSOID_CLIENT_ID`: a client from pulsoid.net/ui/api-clients
- variable `ROGUE_CROWDCONTROL_APP_ID`: a Signals app from
  dev.crowdcontrol.live (My Apps)
- secret `ROGUE_HYPERATE_API_KEY`: requested at hyperate.io/api. It ends up
  inside the installer, where a determined person can read it, so ask
  HypeRate whether that is fine for a public app.

Tiltify needs a client secret, which can't be shipped in an app; users
create their own.

## 6. The Stream Deck plugin

It ships inside the installers (`streamdeck/release/`), and
`npm run set-version` rebuilds it with the new version. To list it in
Elgato's Marketplace as well, submit the same file through a Maker account.

## What the installers do

- **Windows** (`src-tauri/windows/hooks.nsh`): installs for the current user
  (no admin needed) and registers OBS's Vulkan layer for game capture of
  Vulkan games under `HKCU\Software\Khronos\Vulkan\ImplicitLayers`, as OBS's
  own installer does; uninstalling removes it. The GPL licence is shown
  first. WebView2 is downloaded if missing.
- **macOS**: a `.dmg` with the app; first use asks for camera, microphone and
  screen-recording permission (texts in `src-tauri/Info.plist`).
- Both include `LICENSE` and `THIRD-PARTY-NOTICES.md` (Settings › About).

## Licence obligations

Rogue Studio is GPL-2.0-or-later and ships libobs (GPL), FFmpeg/x264 (GPL as
built by OBS) and Vosk (Apache-2.0, which makes builds with it GPL-3.0).
When you distribute installers, also make the corresponding source code
available, e.g. the tagged commit on GitHub (the release workflow sets the
About page's source link to your repository), and keep
THIRD-PARTY-NOTICES.md current (`npm run notices -- --check` runs in CI).
