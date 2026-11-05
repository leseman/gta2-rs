#!/bin/bash
# Build release binaries first
echo "Building release binaries..."
cargo build --release

# Create unified directory
UNIFIED="gta2-unified"
rm -rf "$UNIFIED"
mkdir -p "$UNIFIED"

# Copy manager binary
cp target/release/gta2-manager-rs "$UNIFIED/"

# Copy game binary
cp target/release/gta2 "$UNIFIED/"

# Copy game data
cp -r GTA2/data "$UNIFIED/"
cp -r GTA2/player "$UNIFIED/"

# Copy settings if exists
if [ -f gta2.toml ]; then
    cp gta2.toml "$UNIFIED/"
fi

# Copy font if exists
if [ -f MicrogrammaD-Bold.ttf ]; then
    cp MicrogrammaD-Bold.ttf "$UNIFIED/"
fi

echo ""
echo "=== Setup complete! ==="
echo "Directory: $UNIFIED/"
echo ""
echo "To run the manager (no parameters needed — loads gta2.toml + game data from this dir):"
echo "  cd $UNIFIED && ./gta2-manager-rs"
echo ""
echo "To run the game directly (no parameters needed):"
echo "  cd $UNIFIED && ./gta2 --game-root . --settings ./gta2.toml"
echo ""
echo "Everything is in one directory - font, settings, game data, and both binaries."
