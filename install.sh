#!/bin/sh
# Builds hatch, installs it, publishes the bundled modules and registers it with Claude Code.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
if [ -z "${RUSTUP_TOOLCHAIN:-}" ] && command -v rustup >/dev/null; then
  RUSTUP_TOOLCHAIN=$(rustup toolchain list | cut -d- -f1 | sort -V | tail -1)
  export RUSTUP_TOOLCHAIN
fi
cargo build --release --manifest-path "$here/hatch/Cargo.toml"
install -Dm755 "$here/hatch/target/release/hatch" "$HOME/.local/bin/hatch"
cd "$here/modules"
# dependencies first
"$HOME/.local/bin/hatch" publish theme spring icons button-group wavy-progress drop-zone track-list queue audio-player window
# modules others have shared; not needed to use the bundled ones
"$HOME/.local/bin/hatch" sync || echo "could not fetch shared modules; run hatch sync later"
if command -v claude >/dev/null && ! claude mcp get hatchlings >/dev/null 2>&1; then
  claude mcp add --scope user hatchlings -- "$HOME/.local/bin/hatch" mcp
fi
