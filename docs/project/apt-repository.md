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

4. **Publish**: push a release tag (`git tag v0.2.7 && git push origin v0.2.7`, matching the version in `Cargo.toml`). The *Release* workflow builds the `.deb`; the *Apt repository* workflow then rebuilds and signs the repository and deploys it to `https://ddompe.github.io/rustflare/`. You can also start *Apt repository* by hand from the Actions tab.

## On each Pi or Linux computer

```
curl -fsSL https://ddompe.github.io/rustflare/skyctl.gpg | sudo tee /usr/share/keyrings/skyctl-archive-keyring.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/skyctl-archive-keyring.gpg arch=$(dpkg --print-architecture)] https://ddompe.github.io/rustflare stable main" | sudo tee /etc/apt/sources.list.d/skyctl.list
sudo apt update && sudo apt install skyctl
```

Afterwards `sudo apt update && sudo apt upgrade` updates SkyCtl along with the system.

**One pool and one `Packages` file per architecture** (`pool/main/arm64`, `pool/main/amd64`, `dists/stable/main/binary-arm64` and `binary-amd64`), and `Architectures: arm64 amd64` in the signed `Release`. Releases before 0.14.0 have no amd64 package, so the amd64 list starts at 0.14.0. After the first release with both, check that `https://ddompe.github.io/rustflare/dists/stable/main/binary-amd64/Packages` lists it. As before, an update restarts the service, so do not upgrade in the middle of an observation.

## Rotating the key

Generate a new key, replace the two secrets, run *Apt repository*, and on each Pi replace `/usr/share/keyrings/skyctl-archive-keyring.gpg` with the new public key.
