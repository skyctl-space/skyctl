# The Windows app (experimental)

Stage 3 of the [Windows proposal](windows-support-proposal-2026-12-24.md), under [ADR 0094](../adr/0094-windows-is-experimental-and-never-costs-linux.md). What the person reads is [desktop/shell/README.md](../../desktop/shell/README.md), attached to each release as `SkyCtl-Windows-README.txt`.

## What it is

`desktop/shell/` is a thin Tauri 2 app with **its own Cargo workspace**, outside `crates/*`, so nothing on Linux compiles it.

- It ships `skyctl-server.exe` and `skyctl-stack.exe` (the GNU cross-build that `windows.yml` checks), the web UI, and in `lib\` the makers' Windows libraries named in `desktop/shell/vendor-dlls.json` (every camera maker's, with ZWO's and Player One's accessory libraries; ADR 0043, addendum of 2026-12-24), with their licences and notices in `notices\`. The installed app loads each one on the Windows runner (`skyctl-server.exe --diag-libraries`; no device). The Visual C++ runtimes (2008 for `EFW_filter.dll` and `CAA_SRC.dll`, 2015 or later for `SVBCameraSDK.dll`) are not shipped: Microsoft's pages say redistribution is permitted only for licensed Visual Studio users (checked 2026-12-24), and nobody has accepted such a licence for this project. `installer-hooks.nsh` offers Microsoft's download when one is missing. `scripts/fetch-windows-vendor-dlls.py` takes each library from the vendor release when it has it (asset `windows-x64-<file>`), else from the maker's download, pinned by sha256; to make the build independent of the makers' sites, upload them there once: `gh release upload vendor-sdks-2026-12 windows-x64-*.dll`. It passes the server `--web-dir`, `--config-file` (in `%LOCALAPPDATA%\app.skyctl.desktop`) and `--data-dir` (`Pictures\SkyCtl`). The stacker is the server's to start, not the shell's.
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

The app can only be built for a release whose server records on Windows (the first one after 0.33.1): the check of the installed app records and stacks, and older tags have neither that nor the library list. A dry run that attaches nothing: leave `tag` empty.

Assets: `SkyCtl-Windows-experimental_<version>_x64-setup.exe`, `SkyCtl-Windows-README.txt`, and with the update key also `….exe.sig` and `latest.json`. Before they are published, `scripts/windows-updater-key-check.py` checks that the signature was made by the key of `SKYCTL_UPDATER_PUBKEY`.

On a Mac or Linux the shell can be type-checked and its decisions tested (`cargo test --workspace` in `desktop/shell`; `cargo check` needs placeholder files in `stage/`, `stage/lib/` included), but the installer is built only on a Windows runner.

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

The tray menu apart from *Check for updates* and *Save diagnostics...*, the dialogs, "Start with Windows", downloads of files through the window, an end of the Windows session, WebView2 missing, guiding, and any device other than a Player One Apollo-M MINI, a ZWO ASI462MM and a ZWO AM3 over USB on one PC. A real update (0.34.0 to 0.35.0) worked there ([first trial with real hardware](2026-12-25-windows-first-hardware-trial.md)).

## Diagnostics

`crates/windiag` makes the zip and keeps the crash records (`crashes\` in the app's folder, the last 10). The shell uses it for the tray's *Save diagnostics...* and `SkyCtl.exe --diagnostics <file.zip>`, so that it works with the server dead; the server uses it for the web page (`platform/diag.rs`). Its scrubbing is tested on every system (`cargo test -p skyctl-windiag`); it follows `scripts/skyctl-diag`, so a new rule there belongs here too. The shell waits for the server process to end and records an exit nobody asked for, and keeps `shell.log` and the last four `server.log` files.
