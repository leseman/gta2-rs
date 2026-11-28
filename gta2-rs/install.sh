#!/bin/bash
# Install the freshly built binaries into the unified directory.
#
# Usage: ./install.sh [unified-dir]     (default: gta2-unified)
#
# The binaries are copied to a temporary name and then renamed into place
# instead of being overwritten with a plain `cp`.  A plain `cp` writes into
# the existing inode, and macOS then refuses to execute that file: the
# process is killed at launch with
#
#     SIGKILL (Code Signature Invalid) / "Invalid Page"
#
# (see ~/Library/Logs/DiagnosticReports/gta2-*.ips).  `codesign -v` still
# reports the file as valid, because the embedded ad-hoc signature is
# fine - it is the kernel's cached validation of the *old* inode that is
# stale.  Renaming gives the file a fresh inode, so it is validated from
# scratch.
set -e
cd "$(dirname "$0")"

UNIFIED="${1:-gta2-unified}"
mkdir -p "$UNIFIED"

# The Cargo workspace root is the parent directory, so the release build
# lands in ../target/release - not in gta2-rs/target/release.
BUILD_DIR="${CARGO_TARGET_DIR:-../target}/release"

install_binary() {
    local src="$1" name="$2"
    if [ ! -f "$src" ]; then
        echo "missing $src - run 'cargo build --release' first" >&2
        exit 1
    fi
    cp "$src" "$UNIFIED/$name.new"
    chmod +x "$UNIFIED/$name.new"
    mv -f "$UNIFIED/$name.new" "$UNIFIED/$name"
    echo "installed $UNIFIED/$name"
}

install_binary "$BUILD_DIR/gta2" gta2

echo ""
echo "Done.  Run the game with:"
echo "  cd $UNIFIED && ./gta2"
