#!/bin/sh
# Builds dab, installs it and adds it to the app menu.
set -eu
cd "$(dirname "$0")"
cargo install --path . --locked
bin=${CARGO_HOME:-$HOME/.cargo}/bin/dab

if [ "$(uname -s)" = Darwin ]; then
    app=$HOME/Applications/dab.app/Contents
    mkdir -p "$app/MacOS"
    printf '#!/bin/sh\nexec "%s" gui\n' "$bin" > "$app/MacOS/dab"
    chmod +x "$app/MacOS/dab"
    cat > "$app/Info.plist" <<END
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>dab</string>
<key>CFBundleIdentifier</key><string>dev.dab.app</string>
<key>CFBundleExecutable</key><string>dab</string>
<key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>
END
    exit 0
fi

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
