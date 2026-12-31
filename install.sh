#!/bin/sh
# Builds dab, installs it and adds it to the app menu.
set -eu
cd "$(dirname "$0")"
cargo install --path . --locked
apps=${XDG_DATA_HOME:-$HOME/.local/share}/applications
mkdir -p "$apps"
cat > "$apps/dab.desktop" <<END
[Desktop Entry]
Type=Application
Name=dab
Comment=Quick video and audio jobs
Exec=${CARGO_HOME:-$HOME/.cargo}/bin/dab gui %f
Icon=applications-multimedia
Categories=AudioVideo;
MimeType=video/mp4;video/x-matroska;video/webm;video/quicktime;audio/mpeg;audio/mp4;
END
