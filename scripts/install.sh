#!/bin/sh
# Installs anvil from a GitHub release, checking its SHA-256.
#
#   install.sh [VERSION] [DIR]
#
# VERSION is a release tag (`v0.1.0`) or `latest` (the default); DIR is where `anvil`
# goes (default `~/.local/bin`). `ANVIL_VERSION`, `ANVIL_INSTALL_DIR` and `ANVIL_REPO`
# say the same. With `gh` and a token (`GH_TOKEN`), the release is downloaded through
# GitHub's API, which a private repository needs; else from its public URL.
#
# `ANVIL_DOWNLOAD_URL` replaces `https://github.com/<repo>/releases`: the archives are
# looked for at `<url>/download/<tag>/` (or `<url>/latest/download/`), as GitHub has them.

set -eu

repo="${ANVIL_REPO:-leostera/anvil}"
version="${1:-${ANVIL_VERSION:-latest}}"
dir="${2:-${ANVIL_INSTALL_DIR:-$HOME/.local/bin}}"

fail() {
  echo "install.sh: $*" >&2
  exit 1
}

os="$(uname -s)"
arch="$(uname -m)"
case "$os/$arch" in
  Linux/x86_64) target=x86_64-unknown-linux-gnu ;;
  Linux/aarch64 | Linux/arm64) target=aarch64-unknown-linux-gnu ;;
  Darwin/arm64) target=aarch64-apple-darwin ;;
  Darwin/x86_64) target=x86_64-apple-darwin ;;
  *) fail "anvil has no release for $os on $arch: build it with \`cargo install --git https://github.com/$repo anvil\`" ;;
esac

archive="anvil-$target.tar.gz"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT INT TERM

if [ -z "${ANVIL_DOWNLOAD_URL:-}" ] && command -v gh >/dev/null 2>&1 && [ -n "${GH_TOKEN:-${GITHUB_TOKEN:-}}" ]; then
  # `gh release download` takes no tag for the latest release.
  tag=""
  [ "$version" = latest ] || tag="$version"
  # shellcheck disable=SC2086 # an empty tag is no argument
  gh release download $tag --repo "$repo" --dir "$work" \
    --pattern "$archive" --pattern "$archive.sha256" ||
    fail "no $archive in release ${tag:-latest} of $repo"
else
  base="${ANVIL_DOWNLOAD_URL:-https://github.com/$repo/releases}"
  if [ "$version" = latest ]; then
    url="$base/latest/download"
  else
    url="$base/download/$version"
  fi
  for file in "$archive" "$archive.sha256"; do
    curl --fail --silent --show-error --location --retry 3 \
      --output "$work/$file" "$url/$file" ||
      fail "couldn't download $url/$file"
  done
fi

expected="$(cut -d ' ' -f 1 "$work/$archive.sha256")"
if command -v sha256sum >/dev/null 2>&1; then
  actual="$(sha256sum "$work/$archive" | cut -d ' ' -f 1)"
else
  actual="$(shasum -a 256 "$work/$archive" | cut -d ' ' -f 1)"
fi
[ "$expected" = "$actual" ] || fail "$archive's SHA-256 is $actual, but its release says $expected"

tar -xzf "$work/$archive" -C "$work"
mkdir -p "$dir"
install -m 0755 "$work/anvil-$target/anvil" "$dir/anvil"
echo "Installed $("$dir/anvil" --version) to $dir/anvil"
