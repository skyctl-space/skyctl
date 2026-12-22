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

4. **Publish**: push a release tag (`git tag v0.2.7 && git push origin v0.2.7`, matching the version in `Cargo.toml`). The *Release* workflow builds the `.deb`; the *Apt repository* workflow then rebuilds and signs the repository and deploys it to `https://skyctl-space.github.io/skyctl/`. You can also start *Apt repository* by hand from the Actions tab.

## On each Pi or Linux computer

```
curl -fsSL https://skyctl-space.github.io/skyctl/skyctl.gpg | sudo tee /usr/share/keyrings/skyctl-archive-keyring.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/skyctl-archive-keyring.gpg arch=$(dpkg --print-architecture)] https://skyctl-space.github.io/skyctl stable main" | sudo tee /etc/apt/sources.list.d/skyctl.list
sudo apt update && sudo apt install skyctl
```

Afterwards `sudo apt update && sudo apt upgrade` updates SkyCtl along with the system.

**One pool and one `Packages` file per architecture** (`pool/main/arm64`, `pool/main/amd64`, `dists/stable/main/binary-arm64` and `binary-amd64`), and `Architectures: arm64 amd64` in the signed `Release`. Releases before 0.14.0 have no amd64 package, so the amd64 list starts at 0.14.0. After the first release with both, check that `https://skyctl-space.github.io/skyctl/dists/stable/main/binary-amd64/Packages` lists it. As before, an update restarts the service, so do not upgrade in the middle of an observation.

## The rename to SkyCtl: what is no longer published

<!-- rustflare-legacy:begin -->
Since 0.27 the repository lists `skyctl` only. The packages of the old name (`rustflare_*` of the releases up to 0.24, the transitional `rustflare` 0.25), the old key file names (`rustflare.gpg`, `rustflare.asc`) and the build of the stub for the old address (`ddompe.github.io/rustflare`, the artifact `bridge-site`) are gone from `apt-repo.yml`. The stub that the owner published from the 0.26 run stays as it is, frozen at 0.26 (the right version for a box still on 0.24: it moves that box, see [Updating](../guide/updating.md#coming-from-rustflare-024-or-older)); retire it (delete the folder `rustflare/` of `ddompe/ddompe.github.io`) three months after the 0.25 release, mid-March 2027. Never create a repository `skyctl-space/skyctl` again (it would end every redirect), and never a repository `ddompe/rustflare`.
<!-- rustflare-legacy:end -->

## The manual on the site

The *Site* workflow publishes two copies of the user manual (owner's decision of 2026-12-22: the manual shows the latest release, never a feature that no release has):

- `/manual/` is built from the **latest stable release tag** (`vX.Y.Z`). A run started by a *Release* run builds that run's own tag; a push to `main` or a manual run takes the newest stable tag of `gh release list` (a beta, a `sky-colour-*` release or any other name is skipped); with no stable release yet it falls back to `main`. `scripts/site-manual-ref.sh` decides, `scripts/test-site-manual-ref.sh` holds the cases (run by CI).
- `/manual/next/` is built from `main` and is titled "SkyCtl (development version)", with a bar at the foot of every page saying so, so the pages about unreleased features stay readable. A push to `main` that touches `docs/**` or `mkdocs.yml` rebuilds it (the paths filter of the workflow is unchanged).

The apt files, the landing page and the `APT_PUBLISH` switch are built from `main` as before. A change to a guide page therefore shows in `/manual/next/` at once and in `/manual/` with the next release. A page that must be fixed in the released manual before the next release needs a release.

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

<<<<<<< HEAD
The push is one orphan commit, forced over the last. It holds only the small signed files: `dists/`, `skyctl.gpg`, `skyctl.asc`, `index.html` and `CNAME`. **The packages (`pool/`) are not pushed**: GitHub refuses a file over 100 MB in git, a package is about 100 MB, and the pool (about 410 MB and growing) would also meet the 1 GB limit of a Pages site. In `both` and `repo` the packages are the **release assets** of the release, and the host named by `APT_DOMAIN` redirects to them: a Cloudflare Single Redirect rule on that host turns

```
https://<APT_DOMAIN>/pool/main/<arch>/skyctl_<ver>-1_<arch>.deb
```

into

```
https://github.com/skyctl-space/skyctl/releases/download/v<ver>/skyctl_<ver>-1_<arch>.deb
```

(a 302 first, a 301 after a soak). The signed `Packages` files keep their normal `Filename: pool/main/<arch>/...` and their SHA-256, so apt checks whatever the redirect serves. The rule holds only while every release tag is `v<ver>` and every package is `<ver>-1` (release.yml checks the first and builds the second); the workflow step *Check that every package of the index is a release asset* fails the run, before anything is published, when a `Filename` does not follow that shape or a release asset answers neither 200 nor 302.
=======
The push is one orphan commit, forced over the last (the history of the packages would only grow; the repository holds about 410 MB, the Pages limit is 1 GB).

## The colour sky picture package (`skyctl-sky-colour`, ADR 0089)

A second package lives in the same repository: the colour all-sky pictures of the sky map, `Architecture: all`, about 83 MB, with its own version (`0.1.0~beta.5-1`, the picture's) and its own release. It is the one case where the repository has a package that is not tied to an app release.

- **Where it comes from.** `release.yml` builds it (`scripts/build-colour-deb.py`, from the pin in `vendor/sky-colour-manifest.json`) and publishes it as the asset of a release **of its own**, tag `sky-colour-<v>` and asset `skyctl-sky-colour_<v>_all.deb`, where `<v>` is the package version with `~` written `.` (`0.1.0.beta.5-1`; `python3 scripts/build-colour-deb.py --print tag` and `--print asset` print them), **only when that tag does not exist yet**. An app release leaves it alone. A new picture means a bump of the manifest (a pull request) and the next app release creates the new release.
- **What the index does.** The *Site* workflow downloads every `sky-colour-*` release's asset into `pool/main/all/`, and `apt-ftparchive` writes its entry (`Architecture: all`, `Filename: pool/main/all/skyctl-sky-colour_<v>_all.deb`) into the `Packages` of **both** `binary-arm64` and `binary-amd64`; the signed `Release` still says `Architectures: arm64 amd64`. In `APT_PUBLISH=pages` the pool is inside the Pages site as before (83 MB is under the limits); in `both` and `repo` the file is NOT pushed, and the step *Check that the colour picture package is a release asset* fails the run before anything is published when a file of `pool/main/all` has no asset at `https://github.com/<repo>/releases/download/sky-colour-<v>/skyctl-sky-colour_<v>_all.deb`.
- **The second redirect rule (the owner adds it in Cloudflare, with the one for `skyctl_*`).** Single Redirect, wildcard pattern, 302 (301 after a soak), query string not kept:

  ```
  Request URL:  https://apt.skyctl.app/pool/main/all/skyctl-sky-colour_*_all.deb
  Target URL:   https://github.com/skyctl-space/skyctl/releases/download/sky-colour-${1}/skyctl-sky-colour_${1}_all.deb
  ```

  Check once it is in place: `curl -sI https://apt.skyctl.app/pool/main/all/skyctl-sky-colour_0.1.0.beta.5-1_all.deb` answers 302 with that `location`, and `sudo apt update && sudo apt install skyctl-sky-colour` on a clean Pi fetches it. Until the rule exists and until the first release of the picture has been made, a repository in `both` or `repo` has no colour package and the app says so calmly.
- **Order of the first time.** Merge this change; the next app release creates `sky-colour-0.1.0.beta.5-1` (in the same run, before it creates the app's own release) and the *Site* run after it lists both. A box that updates from 0.30.0 before the colour package is in the index simply has no pictures until it is (a calm line in Settings > Sky says so); nothing is held back.
>>>>>>> 7746ffc2 (The colour sky picture is a package of its own, skyctl-sky-colour (ADR 0089))
