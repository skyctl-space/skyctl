# The Windows app (experimental)

Stage 3 of the [Windows proposal](windows-support-proposal-2026-12-24.md), under [ADR 0094](../adr/0094-windows-is-experimental-and-never-costs-linux.md). What the person reads is [windows/shell/README.md](../../windows/shell/README.md), attached to each release as `SkyCtl-Windows-README.txt`.

## What it is

`windows/shell/` is a thin Tauri 2 app with **its own Cargo workspace**, outside `crates/*`, so nothing on Linux compiles it.

- It ships `skyctl-server.exe` and `skyctl-stack.exe` (the GNU cross-build that `windows.yml` checks) and the web UI. It passes the server `--web-dir`, `--config-file` (in `%LOCALAPPDATA%\app.skyctl.desktop`) and `--data-dir` (`Pictures\SkyCtl`). The stacker is the server's to start, not the shell's.
- The window shows `http://localhost:8080`. There is no capability file, so the page has no Tauri API. Links that lead elsewhere open in the browser.
- The server is **not** tied to the app: if the app dies, the server goes on, and the next start attaches to it.
- Quit and update ask `GET /api/status` (with the box's `local-read-token` when a password is set) and refuse while the server works (`logic/src/lib.rs`; an answer that cannot be read counts as busy). A test checks every field it reads against `docs/reference/openapi.json`. The server is stopped with Ctrl+C on its own hidden console, which is the server's ordinary clean stop.
- An installer run by hand refuses while the server runs (`installer-hooks.nsh`).

Deviations from the proposal: the server is started with `std::process` and not the Tauri shell plugin (it needs its own console and log file, and must outlive the app); `SkyCtl.exe --quit` was added, for the runner's check.

## Build and release

`.github/workflows/windows-app.yml` runs after each successful Release, on a pull request that changes the app, and by hand. It is apart from `release.yml`: a failure leaves the Linux release as it is, only without the Windows files. To repeat it, or to attach the app to a release that exists:

```sh
gh workflow run windows-app.yml --repo skyctl-space/skyctl -f tag=vX.Y.Z
```

For a tag from before the app existed, the server and the web UI come from the tag and the shell from the branch the workflow runs on. A dry run that attaches nothing: leave `tag` empty.

Assets: `SkyCtl-Windows-experimental_<version>_x64-setup.exe`, `SkyCtl-Windows-README.txt`, and with the update key also `….exe.sig` and `latest.json`.

On a Mac or Linux the shell can be type-checked and its decisions tested (`cargo test --workspace` in `windows/shell`; `cargo check` needs placeholder files in `stage/`), but the installer is built only on a Windows runner.

## The update key (the owner's)

The updater accepts only an installer signed with this key. It is Tauri's own signature, not Windows code signing. **Losing the key, or its password, strands every installed copy**: they could only be updated by hand. Whoever holds it can put a program on every computer that runs the app.

Once, on your computer (Node is enough):

```sh
npx --yes @tauri-apps/cli@2.13.1 signer generate -w ~/.tauri/skyctl-updater.key     # asks for a password: choose one
```

Back up `~/.tauri/skyctl-updater.key` **and** the password, in two places that are not this computer or GitHub (a password manager and an offline copy). GitHub never shows a secret again. Then:

```sh
gh secret set TAURI_SIGNING_PRIVATE_KEY --repo skyctl-space/skyctl < ~/.tauri/skyctl-updater.key
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD --repo skyctl-space/skyctl          # type the password at the prompt
gh variable set SKYCTL_UPDATER_PUBKEY --repo skyctl-space/skyctl < ~/.tauri/skyctl-updater.key.pub
```

Never commit the private key. Without the secret the installer is built with no updater; with the secret and no variable the build fails and says so.

Installs made **before** the key was set have no updater: install the next version by hand once. The app reads `latest.json` from the latest release (`releases/latest/download/latest.json`); while the Windows job of a new release has not finished, or if it failed, there is nothing to offer and nothing happens.

## Untested

The tray menu, the dialogs, "Start with Windows", a real update from one version to the next, downloads of files through the window, an end of the Windows session, WebView2 missing, and anything with a real device.
