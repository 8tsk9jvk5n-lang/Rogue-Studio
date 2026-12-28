# Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io),
certificate by [SignPath Foundation](https://signpath.org).

*Status: applying to SignPath Foundation's open-source programme. Releases up
to now are unsigned.*

This policy covers the Windows releases of Rogue Studio published at
https://github.com/8tsk9jvk5n-lang/Rogue-Studio/releases.

## What is signed

- `Rogue Studio_<version>_x64-setup.exe`, the Windows installer
- `rogue-studio-desktop.exe`, the program inside it

Both are built by GitHub Actions (`.github/workflows/release.yml`) from this
public repository, on GitHub's own machines, and every release is approved by
hand before it is signed.

The installer also carries open-source components that Rogue Infinite doesn't
make. They are not signed with this certificate; they keep their makers'
signatures, or have none:

- OBS Studio's libobs, its plug-ins and FFmpeg, from the official OBS Studio
  release (signed by the OBS Project)
- Vosk, the offline speech recognition library (unsigned, from its official
  package)
- Microsoft's WebView2 installer, when it is needed (signed by Microsoft)

The macOS versions are not covered by this policy.

## Team

Rogue Studio is made and maintained by Rogue Infinite.

| Role | Members |
|---|---|
| Committers and reviewers | [Rogue Infinite (@8tsk9jvk5n-lang)](https://github.com/8tsk9jvk5n-lang) |
| Approvers | [Rogue Infinite (@8tsk9jvk5n-lang)](https://github.com/8tsk9jvk5n-lang) |

- **Committers** may change the source without further review.
- **Reviewers** review every change from anyone else (pull requests) before it
  is merged.
- **Approvers** approve every signing request.

Everyone in these roles uses multi-factor authentication for GitHub and
SignPath.

## Privacy

Rogue Studio doesn't send information to other networked systems unless you
ask it to, with two exceptions described in the [privacy policy](PRIVACY.md):
at start, two OBS components download updated lists (streaming services, game
capture compatibility) from OBS's servers, and releases that can update
themselves check for a newer version, which you can switch off in Settings ›
Updates.

## Installing and uninstalling

The installer installs for the current Windows user and registers OBS's
Vulkan layer for that user, so that game capture works with Vulkan games.
To uninstall, open **Settings › Apps › Installed apps**, find
**Rogue Studio** and choose **Uninstall**. This also removes the Vulkan layer
registration. Your settings stay in `%APPDATA%\app.roguestudio.desktop`, and
logs and the window's web data in `%LOCALAPPDATA%\app.roguestudio.desktop`,
until you delete those folders; saved sign-ins stay in Windows Credential
Manager under `app.roguestudio.desktop`.
