#!/usr/bin/env bash
# Installs the official binaryen release version_133 (the version used in development) from
# GitHub, checks its SHA-256 and puts its bin/ directory on PATH for the following steps.
set -euo pipefail

VERSION=version_133
case "$RUNNER_OS" in
  Linux)
    arch=x86_64-linux
    sha=2dc9c7813f5375db93d96ead4b78222fcc3e2677bbb832297af4797782a37489 ;;
  macOS)
    arch=arm64-macos
    sha=ad66da82ac13f163e424b1643f16c6dfcccc98b5966296b43e52d3cab04f84a8 ;;
  Windows)
    arch=x86_64-windows
    sha=17a2cbeac6b5693c5fbafab3838d3c65fd9c1eb38b05f5baec6c657e8c84995b ;;
  *) echo "unsupported runner: $RUNNER_OS" >&2; exit 1 ;;
esac

archive="binaryen-${VERSION}-${arch}.tar.gz"
dest="${RUNNER_TEMP:-/tmp}/binaryen"
mkdir -p "$dest"
curl -fsSL --retry 3 -o "$dest/$archive" \
  "https://github.com/WebAssembly/binaryen/releases/download/${VERSION}/${archive}"
if command -v sha256sum >/dev/null; then
  echo "${sha}  $dest/$archive" | sha256sum -c -
else
  echo "${sha}  $dest/$archive" | shasum -a 256 -c -
fi
# Relative names: on Windows GNU tar takes the "D:" of an absolute path for a remote host.
(cd "$dest" && tar -xzf "$archive")
bin="$dest/binaryen-${VERSION}/bin"
if [ "$RUNNER_OS" = Windows ]; then bin=$(cygpath -w "$bin"); fi
echo "$bin" >> "$GITHUB_PATH"
