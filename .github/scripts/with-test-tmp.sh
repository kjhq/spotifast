#!/usr/bin/env bash
# Usage: .github/scripts/with-test-tmp.sh cargo test --locked --all-targets
# Runs a command with its own temporary folder and deletes the folder afterwards.
# The Rust tests leave hundreds of folders per run, and /tmp is often held in RAM.
# Keep the path short: the single-instance tests put a Unix socket in the folder,
# and a socket path has a limit of about 100 characters.
[ $# -gt 0 ] || { echo "usage: $0 COMMAND [ARGUMENT...]" >&2; exit 2; }
folder=$(mktemp -d /tmp/sf.XXXXXX) || exit 1
trap 'rm -rf "$folder"' EXIT
TMPDIR=$folder "$@"
