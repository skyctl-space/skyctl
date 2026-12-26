# Apt repository setup (maintainers)

How the maintainer publishes the signed apt repository. Using it on a Pi is described in [Updating](../guide/updating.md#with-the-signed-apt-repository). With the repository, a Pi installs and upgrades SkyCtl with plain `apt`, and every package is checked against your signature (the SHA-256 file next to a release only protects against corruption, not against a tampered release).

## One-time setup (you, about 10 minutes)

1. **Make a signing key** on your Mac (keep the private key safe; it can sign anything as "SkyCtl"):

   ```
   gpg --quick-generate-key "SkyCtl apt <your-email>" ed25519 sign 5y
   gpg --list-secret-keys --keyid-format long          # note the long key id (after ed25519/)
   ```

   Choose a passphrase when asked (or none; then leave the passphrase secret empty).

2. **Add it to the GitHub repository** (Settings > Secrets and variables > Actions > New repository secret):

   - `APT_GPG_PRIVATE_KEY`: the output of `gpg --armor --export-secret-keys <keyid>`
   - `APT_GPG_PASSPHRASE`: the passphrase (create the secret even if empty)

   Back the private key up somewhere offline (`gpg --armor --export-secret-keys <keyid> > skyctl-apt-key.asc`, then keep it in your password manager). Delete the file from the disk you do not trust.

3. **Turn on Pages**: Settings > Pages > Source: **GitHub Actions**.

4. **Publish**: push a release tag (`git tag v0.2.7 && git push origin v0.2.7`, matching the version in `Cargo.toml`). The *Release* workflow builds the `.deb`; the *Apt repository* workflow then rebuilds and signs the repository and deploys the manual to `https://skyctl.app/skyctl/manual/` and the apt files to `https://apt.skyctl.app/` ([ADR 0088](../adr/0088-the-site-and-the-apt-repository-live-at-skyctl-app.md), [cutover](skyctl-app-cutover.md)). You can also start *Apt repository* by hand from the Actions tab.

## On each Pi or Linux computer

```
curl -fsSL https://apt.skyctl.app/skyctl.gpg | sudo tee /usr/share/keyrings/skyctl-archive-keyring.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/skyctl-archive-keyring.gpg arch=$(dpkg --print-architecture)] https://apt.skyctl.app stable main" | sudo tee /etc/apt/sources.list.d/skyctl.list
sudo apt update && sudo apt install skyctl
```

Afterwards `sudo apt update && sudo apt upgrade` updates SkyCtl along with the system.

**A computer that still uses `https://skyctl-space.github.io/skyctl` must change its line: `apt update` fails on that address** (GitHub redirects it to plain `http`, which apt refuses; [cutover](skyctl-app-cutover.md#b4-results-2026-12-22-release-0310-clean-containers)). Run once:

```sh
sudo sed -i 's#https://skyctl-space.github.io/skyctl#https://apt.skyctl.app#' /etc/apt/sources.list.d/skyctl.list && sudo apt update
```

If your file is `skyctl.sources` (the deb822 format), put that name in the command. The key file and the `signed-by` line stay as they are. The other old address, `https://skyctl.space/skyctl`, keeps working.

**One pool and one `Packages` file per architecture** (`pool/main/arm64`, `pool/main/amd64`, `dists/stable/main/binary-arm64` and `binary-amd64`), and `Architectures: arm64 amd64` in the signed `Release`. Releases before 0.14.0 have no amd64 package, so the amd64 list starts at 0.14.0. After the first release with both, check that `https://apt.skyctl.app/dists/stable/main/binary-amd64/Packages` lists it. As before, an update restarts the service, so do not upgrade in the middle of an observation.

## The rename to SkyCtl: what is no longer published

<!-- rustflare-legacy:begin -->
Since 0.27 the repository lists `skyctl` only. The packages of the old name (`rustflare_*` of the releases up to 0.24, the transitional `rustflare` 0.25), the old key file names (`rustflare.gpg`, `rustflare.asc`) and the build of the stub for the old address (`ddompe.github.io/rustflare`, the artifact `bridge-site`) are gone from `apt-repo.yml`. The stub that the owner published from the 0.26 run stays as it is, frozen at 0.26 (the right version for a box still on 0.24: it moves that box, see [Updating](../guide/updating.md#coming-from-rustflare-024-or-older)); retire it (delete the folder `rustflare/` of `ddompe/ddompe.github.io`) three months after the 0.25 release, mid-March 2027. Never create a repository `skyctl-space/skyctl` again (it would end every redirect), and never a repository `ddompe/rustflare`.
<!-- rustflare-legacy:end -->

## The manual on the site

The *Site* workflow publishes two copies of the user manual (owner's decision of 2026-12-22: the manual shows the latest release, never a feature that no release has):

- `/manual/` is built from the **latest stable release tag** (`vX.Y.Z`). A run started by a *Release* run builds that run's own tag; a push to `main` or a manual run takes the newest stable tag of `gh release list` (a beta, a `sky-colour-*` release or any other name is skipped); with no stable release yet it falls back to `main`. `scripts/site-manual-ref.sh` decides, `scripts/test-site-manual-ref.sh` holds the cases (run by CI).
- `/manual/next/` is built from `main` and is titled "SkyCtl (development version)", with a bar at the foot of every page saying so, so the pages about unreleased features stay readable. A push to `main` that touches `docs/**` or `mkdocs.yml` rebuilds it (the paths filter of the workflow is unchanged).

The apt files, the landing page and the `APT_PUBLISH` switch are built from `main` as before. A change to a guide page therefore shows in `/manual/next/` at once and in `/manual/` with the next release. A page that must be fixed in the released manual before the next release needs a release, with one exception: `scripts/site-manual-patch.sh` rewrites the broken apt address of the v0.31.0 install commands to `https://apt.skyctl.app` in the workflow's checkout of the tag (cases in `scripts/test-site-manual-patch.sh`; it changes nothing in a newer release).

## Rotating the key

Generate a new key, replace the two secrets, run *Apt repository*, and on each Pi replace `/usr/share/keyrings/skyctl-archive-keyring.gpg` with the new public key.

## Where the apt files are published (`APT_PUBLISH`)

The *Site* workflow reads four repository variables and one secret; with none set it behaves as it always did (the apt files inside this repository's own Pages site).

| Name | Meaning | Default |
|---|---|---|
| `APT_PUBLISH` (variable) | `pages`: the apt files, packages included, stay inside this repository's own Pages site. `both`: the small signed files are also pushed to their own repository (the project site still serves everything as before). `repo`: only there (the manual's site no longer carries `dists/`, `pool/` or the key) | `pages` |
| `APT_TARGET_REPO` (variable) | the repository that serves the apt files | `skyctl-space/skyctl-apt` |
| `APT_TARGET_BRANCH` (variable) | its Pages branch | `main` |
| `APT_DOMAIN` (variable) | written to its `CNAME` file and on the index page | `apt.skyctl.app` |
| `APT_REPO_TOKEN` (secret) | a token with write access to that one repository (a fine-grained token, contents: write) | none |

The push is one orphan commit, forced over the last. It holds only the small signed files: `dists/`, `skyctl.gpg`, `skyctl.asc`, `index.html` and `CNAME`. **The packages (`pool/`) are not pushed**: GitHub refuses a file over 100 MB in git, a package is about 100 MB, and the pool (about 410 MB and growing) would also meet the 1 GB limit of a Pages site. In `both` and `repo` the packages are the **release assets** of the release, and the host named by `APT_DOMAIN` redirects to them: a Cloudflare Single Redirect rule on that host turns

```
https://<APT_DOMAIN>/pool/main/<arch>/skyctl_<ver>-1_<arch>.deb
```

into

```
https://github.com/skyctl-space/skyctl/releases/download/v<ver>/skyctl_<ver>-1_<arch>.deb
```

(a 302 first, a 301 after a soak). The signed `Packages` files keep their normal `Filename: pool/main/<arch>/...` and their SHA-256, so apt checks whatever the redirect serves. The rule holds only while every release tag is `v<ver>` and every package file is `skyctl_<ver>-1_<arch>.deb` (for a beta `<ver>` is `1.0.0-beta1` in both, although the version inside the package is `1.0.0~beta1-1`: [development.md](development.md#cutting-a-beta); release.yml checks the first and builds the second); the workflow step *Check that every package of the index is a release asset* fails the run, before anything is published, when a `Filename` does not follow that shape or a release asset answers neither 200 nor 302.

## The colour sky picture package (`skyctl-sky-colour`, ADR 0089)

A second package lives in the same repository: the colour all-sky pictures of the sky map, `Architecture: all`, about 83 MB, with its own version (`0.1.0~beta.5-1`, the picture's) and its own release. It is the one case where the repository has a package that is not tied to an app release.

- **Where it comes from.** `release.yml` builds it (`scripts/build-colour-deb.py`, from the pin in `vendor/sky-colour-manifest.json`) and publishes it as the asset of a release **of its own**, tag `sky-colour-<v>` and asset `skyctl-sky-colour_<v>_all.deb`, where `<v>` is the package version with `~` written `.` (`0.1.0.beta.5-1`; `python3 scripts/build-colour-deb.py --print tag` and `--print asset` print them), **only when that tag does not exist yet**. An app release leaves it alone. A new picture means a bump of the manifest (a pull request) and the next app release creates the new release.
- **What the index does.** The *Site* workflow downloads every `sky-colour-*` release's asset into `pool/main/all/`, and `apt-ftparchive` writes its entry (`Architecture: all`, `Filename: pool/main/all/skyctl-sky-colour_<v>_all.deb`) into the `Packages` of **both** `binary-arm64` and `binary-amd64`; the signed `Release` still says `Architectures: arm64 amd64`. In `APT_PUBLISH=pages` the pool is inside the Pages site as before (83 MB is under the limits); in `both` and `repo` the file is NOT pushed, and the step *Check that every package of the index maps to a release asset* fails the run before anything is published when a file of `pool/main/all` has no asset at `https://github.com/<repo>/releases/download/sky-colour-<v>/skyctl-sky-colour_<v>_all.deb`.
- **The second redirect rule (the owner adds it in Cloudflare, with the one for `skyctl_*`; the third, for the drivers, is in the next section).** Single Redirect, wildcard pattern, 302 (301 after a soak), query string not kept:

  ```
  Request URL:  https://apt.skyctl.app/pool/main/all/skyctl-sky-colour_*_all.deb
  Target URL:   https://github.com/skyctl-space/skyctl/releases/download/sky-colour-${1}/skyctl-sky-colour_${1}_all.deb
  ```

  Check once it is in place: `curl -sI https://apt.skyctl.app/pool/main/all/skyctl-sky-colour_0.1.0.beta.5-1_all.deb` answers 302 with that `location`, and `sudo apt update && sudo apt install skyctl-sky-colour` on a clean Pi fetches it. Until the rule exists and until the first release of the picture has been made, a repository in `both` or `repo` has no colour package and the app (which depends on the package since ADR 0089's amendment, but still runs without it) says so calmly in Settings > Sky.
- **Order of the first time.** Merge this change; the next app release creates `sky-colour-0.1.0.beta.5-1` (in the same run, before it creates the app's own release) and the *Site* run after it lists both. A box that updates from 0.30.0 before the colour package is in the index simply has no pictures until it is (a calm line in Settings > Sky says so); nothing is held back.

## The vendor driver packages (`skyctl-driver-<vendor>`, ADR 0090)

The vendors' closed-source libraries are packages of their own, one per vendor, and the app **depends** on each (so `apt install skyctl` brings them, and `apt upgrade` updates a vendor's library without the app and the app without it):

| Package | Holds (in `/opt/skyctl/lib/`) | Version (SDK + revision) |
|---|---|---|
| `skyctl-driver-zwo` | `libASICamera2.so`, `libEFWFilter.so`, `libEAFFocuser.so`, `libCAA.so` | `1.42-2` (the camera SDK's) |
| `skyctl-driver-toupcam` | `libtoupcam.so` | `60.33015.20261024-2` |
| `skyctl-driver-qhy` | `libqhyccd.so`, `qhy-firmware/` (111 files) | `26.07.28-2` |
| `skyctl-driver-playerone` | `libPlayerOnePW.so` (the filter wheel; the camera library comes through the `playerone-sdk-sys` crate and stays in the app) | `1.2.3-2` |
| `skyctl-driver-svbony` | `libSVBCameraSDK.so` | `1.13.4-1` |

- **Architecture per CPU** (`arm64`, `amd64`): the libraries are native. Each has its own `Packages` entry in `binary-arm64` and `binary-amd64` and its file in `pool/main/<arch>/skyctl-driver-<vendor>_<version>_<arch>.deb`.
- **Version** = the SDK version of the package's primary file (`vendor/sdk-manifest.json`, `packages[].primary`) plus `-<package_revision>`. A new SDK version of the primary file restarts the revision at 1; a change of another file of the package, or of the packaging, raises the revision. The app's `Depends` is `>= <package_min>` (the same manifest entry: the first version whose ABI the app's code needs; it moves only when the code needs a newer SDK), and `scripts/build-deb.sh` fails when `crates/server/Cargo.toml` and the manifest disagree.
- **Where it comes from.** `release.yml` builds them with the app (`scripts/build-driver-debs.py`, from the files `scripts/fetch-vendor-sdks.sh` verified) and publishes each vendor as the assets of a release **of its own**, tag `driver-<vendor>-<version>` (`driver-toupcam-60.33015.20261024-1`), holding the arm64 and the amd64 file, **only when that tag does not exist yet**. An app release leaves them alone. A bump of a pin in `vendor/sdk-manifest.json` (a pull request, after `scripts/update-vendor-sdks.sh` and the owner's upload to the vendor release) makes the next release create the new driver release.
- **The third redirect rule (the owner adds it in Cloudflare) covers every driver package.** Single Redirect, wildcard pattern, 302 (301 after a soak), query string not kept:

  ```
  Request URL:  https://apt.skyctl.app/pool/main/*/skyctl-driver-*_*_*.deb
  Target URL:   https://github.com/skyctl-space/skyctl/releases/download/driver-${2}-${3}/skyctl-driver-${2}_${3}_${4}.deb
  ```

  `${1}` is the architecture folder, `${2}` the vendor, `${3}` the version, `${4}` the architecture of the file name. No capture can contain `_` (names are `skyctl-driver-<vendor>_<version>_<arch>.deb`, vendors are one word, versions are digits, dots and one hyphen), so the three `*` after `driver-` cannot match differently. A new vendor needs no new rule. The three rules (app, colour, drivers) are in `packaging/apt-pool-redirects.json` and are, in full (the app's one is the rule of ADR 0088 written in the same wildcard form):

  ```
  https://apt.skyctl.app/pool/main/*/skyctl_*-1_*.deb  ->  https://github.com/skyctl-space/skyctl/releases/download/v${2}/skyctl_${2}-1_${3}.deb
  https://apt.skyctl.app/pool/main/all/skyctl-sky-colour_*_all.deb  ->  https://github.com/skyctl-space/skyctl/releases/download/sky-colour-${1}/skyctl-sky-colour_${1}_all.deb
  https://apt.skyctl.app/pool/main/*/skyctl-driver-*_*_*.deb  ->  https://github.com/skyctl-space/skyctl/releases/download/driver-${2}-${3}/skyctl-driver-${2}_${3}_${4}.deb
  ```

  `scripts/test-apt-pool-redirects.sh` replays the names the build scripts make (and any `Packages` file you give it) against them and checks that this page holds the same text; the *Site* workflow runs the same replay on the real `Packages` files and fails before publishing when a `Filename` matches no rule or the asset it maps to does not exist. Check once it is in place: `curl -sI https://apt.skyctl.app/pool/main/arm64/skyctl-driver-zwo_1.42-1_arm64.deb` answers 302 with `location: https://github.com/skyctl-space/skyctl/releases/download/driver-zwo-1.42-1/skyctl-driver-zwo_1.42-1_arm64.deb`.
- **The first time.** The next app release creates the four `driver-*` releases in the same run (before the app's own release) and the *Site* run after it lists them. The app's `Depends` makes `apt upgrade` take the new `skyctl` together with the drivers and the colour package (`apt-get upgrade` holds `skyctl` back for the new dependencies; `sudo apt install skyctl` or `apt-get dist-upgrade` takes them, as ADR 0089 says). A box on an apt line that has no driver packages yet cannot upgrade: the index and the redirect must exist before the release is announced.

The order of the switch to `apt.skyctl.app`, the checks and the rollback are in [skyctl-app-cutover.md](skyctl-app-cutover.md) (ADR 0088). Use `both` only on the cutover day, until the redirects from the old addresses are verified, then `repo`.
