#!/bin/sh
# Builds the release edition from this checkout and installs it for the current user,
# starting at login. Re-run it to update. Nothing outside your home directory is touched.
set -eu
cd "$(dirname "$0")/.."

(cd ui && npm ci && npm run build)
cargo build --release

install -Dm755 target/release/helm-core "$HOME/.local/bin/helm-core"
install -Dm644 contrib/helm-core.service "$HOME/.config/systemd/user/helm-core.service"

systemctl --user daemon-reload
if systemctl --user is-active --quiet helm-core; then
  echo "Restarting helm-core. Running sessions stop and come back as 'Stopped'; use Resume to continue them."
  systemctl --user restart helm-core
else
  systemctl --user enable --now helm-core
fi

echo "Installed. Open the app once with the link from:  helm-core url"
