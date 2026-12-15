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

## The rename to SkyCtl: two package names, the old address, the old key file

<!-- rustflare-legacy:begin -->
The repository lists both package names (ADR 0059): `skyctl` for each architecture, and the old name's packages (`rustflare_*` of every release, and the transitional `rustflare` 0.25, architecture all, listed in both `Packages` files so a box that has the old package is moved by `apt full-upgrade`). The key is the same; it is also published under its old file name (`rustflare.gpg`, `rustflare.asc`) for one more release, and the `skyctl` package ships it as `/usr/share/keyrings/skyctl-archive-keyring.gpg`. When the package of the old name is dropped (0.27), the old key file name and the old packages go from the workflow too.

**The old address.** The repository's address is `<owner>.github.io/<repository>`, and GitHub does not redirect Pages when a repository moves: after the transfer the old address (`ddompe.github.io/rustflare`) is gone. For three months a small user-site repository `ddompe/ddompe.github.io` serves, under `/rustflare/`, a signed stub repository (the same `dists/stable/...`, `pool/` holding the transitional package and the current `skyctl` packages for both architectures, and `rustflare.gpg`), signed with the same key, so that a box that follows the old manual still moves with `sudo apt update && sudo apt full-upgrade`. Whether a user site serves `/rustflare/` once no project site of that name exists is assumed, not read anywhere: prove it with a throwaway folder first. Never create a repository `skyctl-space/skyctl` again (it would end every redirect). Retire the stub three months after the release. <!-- rustflare-legacy -->
<!-- rustflare-legacy:end -->

## Rotating the key

Generate a new key, replace the two secrets, run *Apt repository*, and on each Pi replace `/usr/share/keyrings/skyctl-archive-keyring.gpg` with the new public key.
