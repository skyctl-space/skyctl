# Signing and notarizing the macOS apps

Status: **built, not yet run with a real Apple account.** Until the secrets below exist, every build is exactly what it was: signed ad hoc, not notarized, with a warning in the log (`Apple signing secrets are not set: signing was skipped`). With all of them set, the macOS app workflow signs every Mach-O in `SkyCtl.app` with the Developer ID Application certificate (hardened runtime, secure timestamp), notarizes the app and the disk image with Apple, staples both, and makes the updater archive from the stapled app. Notarization itself could not be tried without the account; the rest was tried with a throwaway self-signed certificate (see [Tested and not tested](#tested-and-not-tested)).

The same scaffolding, with the same secret names, is in `skyctl-space/skyctl-imager` and `skyctl-space/sunlapse` (their own `docs/releasing-macos-signing.md`). One Apple Developer account serves all three, and later the iOS app.

## What the owner does

One time, on the Mac, as the account holder.

1. **Join the Apple Developer Program** (developer.apple.com/programs, individual, paid yearly). Wait for the confirmation mail.
2. **Make the certificate.** Open *Keychain Access > Certificate Assistant > Request a Certificate From a Certificate Authority*. Your email, a common name (for example `SkyCtl signing`), *Saved to disk*, then Continue. This also makes the private key in your keychain.
3. At developer.apple.com/account > *Certificates, IDs & Profiles* > Certificates > **+**, choose **Developer ID Application** (not "Developer ID Installer", not "Apple Development"), upload the `.certSigningRequest`, download the `.cer`, double-click it to add it to the keychain. (Only the account holder can create a Developer ID certificate.)
4. **Export it as .p12.** In Keychain Access, *My Certificates*, expand "Developer ID Application: Your Name (TEAMID)" so the private key shows under it, select the certificate row, *File > Export Items*, format *Personal Information Exchange (.p12)*, set a strong password. Keep the file out of the repository.
5. **Make the App Store Connect API key.** appstoreconnect.apple.com > *Users and Access > Integrations > App Store Connect API > Team Keys > +*. Name `SkyCtl notary`, access **Developer** (or *App Manager*). Download the `AuthKey_XXXXXXXXXX.p8` (it can be downloaded once only). Note the **Key ID** (ten characters) and, at the top of the page, the **Issuer ID** (a UUID).
6. **Find the identity name and the team id:** `security find-identity -v -p codesigning` shows `"Developer ID Application: Your Name (ABCDE12345)"`; `ABCDE12345` is the team id.
7. **Set the secrets** in all three repositories (the names are the same in all of them):

```sh
for R in skyctl-space/skyctl skyctl-space/skyctl-imager skyctl-space/sunlapse; do
  base64 -i cert.p12 | gh secret set APPLE_CERTIFICATE -R "$R"
  gh secret set APPLE_CERTIFICATE_PASSWORD -R "$R"          # paste the .p12 password
  gh secret set APPLE_SIGNING_IDENTITY -R "$R" --body 'Developer ID Application: Your Name (ABCDE12345)'
  gh secret set APPLE_TEAM_ID -R "$R" --body 'ABCDE12345'
  gh secret set APPLE_API_KEY_ID -R "$R" --body 'XXXXXXXXXX'
  gh secret set APPLE_API_ISSUER -R "$R" --body 'xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx'
  gh secret set APPLE_API_KEY_P8 -R "$R" < AuthKey_XXXXXXXXXX.p8
done
```

8. **Try it before a release:** Actions > *macOS app* > Run workflow, branch `main`, tag empty. It builds, signs, notarizes (a few minutes to a quarter of an hour at Apple), staples, installs on the runner and checks it (`spctl` must say `source=Notarized Developer ID`), and attaches nothing. If Apple says no, the log prints Apple's own report file by file. For the Imager: Actions > *Window* > Run workflow.
9. Delete `cert.p12` and the `.p8` from the disk when done (the `.p8` can not be downloaded again; keep it in a password manager if you want it). A secret can be rotated by setting it again.
10. Done after the first notarized release: the install steps of `docs/guide/macos.md` no longer ask for "Open Anyway" (one line stays for older downloads) and `docs/project/macos-app.md` says the release is notarized.

Rules: all of the five required secrets (`APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_API_KEY_ID`, `APPLE_API_ISSUER`, `APPLE_API_KEY_P8`) or none; some without the others fails the run naming the missing ones, so a half-set account never ships an unsigned release by accident. `APPLE_SIGNING_IDENTITY` is optional (the first Developer ID Application identity in the certificate is used), `APPLE_TEAM_ID` is optional (if set, the identity must be of that team). The secrets are read by one step (`scripts/macos-ci-signing.sh setup`) in `macos-app.yml`, which keeps them in a temporary keychain and a key file in the runner's temp folder and removes both at the end (`if: always()`); later steps get them as `SKYCTL_*` variables, never as `APPLE_*`, because Tauri would act on `APPLE_CERTIFICATE` and `APPLE_API_*` itself and sign and notarize a second time. Signing is refused on a self-hosted runner (it would change that Mac's keychains).

## What is signed, and how

`scripts/build-macos-app.sh`, after Tauri's build (Tauri signs the main executable and its sidecars ad hoc, and does not touch the makers' libraries in `Resources/lib`):

1. `scripts/macos-sign.sh sign SkyCtl.app <identity>` finds **every Mach-O file by its magic number** (not by its name), signs them **deepest first** with `--options runtime --timestamp`, then the app itself (which seals the resources and signs the shell's executable). No `--deep`. The files: `MacOS/skyctl-server`, `MacOS/skyctl-stack` (the sidecars), `Resources/lib/*.dylib` (ZWO: ASICamera2, EFWFilter, EAFFocuser, CAA; Player One: Camera, PW; ToupTek; QHY; SVBONY; libusb), the shell. QHY's firmware (111 files, `Resources/lib/qhy-firmware`) and the other data are not Mach-O and are sealed as resources.
2. `macos-sign.sh verify --signed` checks each of them alone (valid, hardened runtime, timestamp, Team ID, no `get-task-allow`) and the bundle with `codesign --verify --deep --strict`.
3. `scripts/macos-notarize.sh SkyCtl.app` zips it with `ditto`, `xcrun notarytool submit --wait` with the API key, prints Apple's log when the answer is not *Accepted*, then `xcrun stapler staple` and `validate`.
4. The updater archive `SkyCtl.app.tar.gz` and its `.sig` are **made again from the stapled app** (Tauri made them from the ad hoc one): `tar` of the app, `tauri signer sign` with the updater key. The updater's own key (`TAURI_SIGNING_PRIVATE_KEY`) is a separate thing and is unchanged; `latest-macos.json` is made from the new `.sig`.
5. `scripts/make-macos-dmg.sh` builds the disk image from the stapled app and signs it with the identity and a timestamp; the build then notarizes and staples the disk image too. `scripts/macos-app-check.sh` re-checks both on the runner (`spctl`, `stapler validate`).

Without the identity step 1 is run with `-` (ad hoc, no runtime, no timestamp): the same inside-out code path, so every ordinary build exercises it, and `scripts/test-macos-sign.sh` (run first in the workflow) tries it on a fake app, also with a throwaway self-signed certificate made on the runner with the hardened runtime and a real timestamp.

## Entitlements

`desktop/shell/entitlements.plist` is **empty**, and is used for the shell and both sidecars. What was checked:

- `com.apple.security.get-task-allow`: never (a debugging entitlement; notarization refuses it; `verify` fails on it).
- `com.apple.security.cs.disable-library-validation`: **not added.** The makers' libraries are loaded with `dlopen` (`skyctl_core::vendorlib`) from `Contents/Resources/lib` inside the bundle, and all of them are ordinary arm64 dylibs with an ad hoc signature (checked on the 2026-12 vendor release: no library has a hardened-runtime or a Team ID signature of its own). Signing them again with our identity gives them our Team ID, which is what library validation asks of a library loaded into a process of ours. libusb is preloaded from the same folder. The consequence: a library that is **not** signed by us and is loaded from outside the bundle is refused by the hardened runtime. That affects only the fallbacks, the `SKYCTL_*_LIB` overrides and the system names (`/usr/local/lib`, Homebrew), which a notarized build does not need because every library ships inside it. If a user ever has to use one, the way is a developer build, or this entitlement added to `entitlements.plist` and the app signed again. The first signed run shows whether the real libraries load: `macos-app-check.sh` runs `skyctl-server --diag-libraries` from the signed, installed app and demands every library says `loaded`.
- `allow-jit`, `allow-unsigned-executable-memory`: no JIT in the Rust programs; the web view's page runs in Apple's own process.
- Bluetooth and USB: the `com.apple.security.device.*` entitlements belong to the App Sandbox; the app is not sandboxed. Bluetooth is asked for with `NSBluetoothAlwaysUsageDescription` (already in `Info.plist`), removable volumes with `NSRemovableVolumesUsageDescription`. Both are TCC questions that do not change with notarization. Not confirmed on a real signed build with a real mount: the first run with a ZWO mount over Bluetooth is a hardware-checklist item.

## What could still fail on the first real notarization

- **A vendor library Apple refuses.** The notary service checks every Mach-O: signed with a Developer ID, hardened runtime, secure timestamp, an SDK of macOS 10.9 or newer, no `get-task-allow`. The libraries were checked for the build SDK (lowest: SVBONY's first slice with SDK 10.13, Player One SDK 13.0, ToupTek 11.3), so an old-SDK refusal is unlikely, but the log names the file if it happens. A universal (fat) library is signed slice by slice by `codesign`; a library with something appended after the code (a licence block, extra data) would break the signature and show in the log as "the signature of the binary is invalid".
- **A timestamp server that does not answer** (`timestamp.apple.com`): `macos-sign.sh` tries four times with a pause; a later run repeats it.
- **The run is long.** Apple answers in minutes but can take longer (`--timeout 90m`, the job's limit is 90 minutes).
- **The disk image's app loses its ticket.** `dmgbuild` copies the app; the check script runs `stapler validate` on the copy and `spctl` on the image, which fails if the ticket did not survive.
- **Library validation** (above): the one place where the real behaviour may differ from the reasoning.
- **A secret pasted wrong**: a `.p12` without its private key (export from *My Certificates* with the key showing), a password with a trailing newline, a `.p8` with its lines changed, a certificate of the wrong kind. `macos-ci-signing.sh` fails at once with the reason for the first two and the identity name.
- **Keychain partition list** on a changed runner image (`set-key-partition-list`): the failure shows as "User interaction is not allowed" from `codesign`.
- The app's name or bundle id changing the identity of an already updated copy: macOS may ask the permission questions again after the first signed update (one of the hardware-checklist rows).

## Tested and not tested

Tested here (macOS, no Apple account): `scripts/test-macos-sign.sh` (fake app, ad hoc, then a throwaway self-signed certificate with the hardened runtime and a real Apple timestamp: inside-out order, flags, `verify`), the tar-and-sign of the updater archive with a throwaway Tauri key, and the build on the macOS workflow, unsigned. **Not tested, because it needs the account:** the certificate import in `macos-ci-signing.sh` with a real `.p12`, notarization and stapling, `spctl` saying "Notarized Developer ID", the libraries loading under the hardened runtime.

## iOS

The same Apple Developer account serves the iOS app later (App Store Connect, provisioning, TestFlight); the certificate above (Developer ID) is for Mac apps distributed outside the App Store only. iOS needs "Apple Distribution" and a provisioning profile, made then.
