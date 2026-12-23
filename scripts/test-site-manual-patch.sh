#!/usr/bin/env bash
# Cases for scripts/site-manual-patch.sh (the correction of the released manual's apt address).
set -eu
cd "$(dirname "$0")"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/docs/guide" "$tmp/want/guide"
# what v0.31.0 says
cat > "$tmp/docs/guide/install.md" <<'MD'
curl -fsSL https://skyctl-space.github.io/skyctl/skyctl.gpg | sudo tee /usr/share/keyrings/skyctl-archive-keyring.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/skyctl-archive-keyring.gpg arch=$(dpkg --print-architecture)] https://skyctl-space.github.io/skyctl stable main" | sudo tee /etc/apt/sources.list.d/skyctl.list
MD
cat > "$tmp/want/guide/install.md" <<'MD'
curl -fsSL https://apt.skyctl.app/skyctl.gpg | sudo tee /usr/share/keyrings/skyctl-archive-keyring.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/skyctl-archive-keyring.gpg arch=$(dpkg --print-architecture)] https://apt.skyctl.app stable main" | sudo tee /etc/apt/sources.list.d/skyctl.list
MD
# what must stay: links to the old site and the command that moves an old box (a newer release's manual)
cat > "$tmp/docs/guide/updating.md" <<'MD'
**If your box still uses `https://skyctl-space.github.io/skyctl`, change it.**
sudo sed -i 's#https://skyctl-space.github.io/skyctl#https://apt.skyctl.app#' /etc/apt/sources.list.d/skyctl.list && sudo apt update
<https://skyctl-space.github.io/skyctl/manual/> and https://skyctl-space.github.io/skyctl/location/
MD
cp "$tmp/docs/guide/updating.md" "$tmp/want/guide/updating.md"
./site-manual-patch.sh "$tmp/docs" >/dev/null
diff -r "$tmp/want" "$tmp/docs" || { echo "FAIL: site-manual-patch.sh"; exit 1; }
[ -z "$(./site-manual-patch.sh "$tmp/docs")" ] || { echo "FAIL: a second run changed something"; exit 1; }
echo "site-manual-patch: all cases pass"
