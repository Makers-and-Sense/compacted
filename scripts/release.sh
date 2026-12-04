#!/usr/bin/env bash
# Release compacted from this Mac: test, build all five binaries, tag, make the GitHub release,
# publish the npm packages, and check that `npx compacted` runs the new version.
#
# Usage: scripts/release.sh VERSION      (VERSION must match Cargo.toml's workspace version)
#
# Needs: an Apple Silicon Mac with rustup, zig and cargo-zigbuild (`brew install zig`,
# `cargo install cargo-zigbuild`), Node.js, the gh CLI signed in, and an npm automation token in
# ~/.npmrc (`//registry.npmjs.org/:_authToken=...`). Docker, if running, smoke-tests the Linux
# binaries. A step that already happened (tag, release, a published package) is skipped, so a
# failed run can be run again.
set -euo pipefail
cd "$(dirname "$0")/.."

version="${1:-}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Usage: scripts/release.sh VERSION" >&2; exit 1; }
grep -q "^version = \"$version\"" Cargo.toml || { echo "Cargo.toml's version is not $version; bump it first." >&2; exit 1; }
[ "$(git rev-parse --abbrev-ref HEAD)" = main ] || { echo "Release from main." >&2; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "Commit or stash your changes first." >&2; exit 1; }
git pull -q --rebase
npm whoami >/dev/null || { echo "npm does not accept the token in ~/.npmrc; put a fresh automation token there." >&2; exit 1; }
gh auth status >/dev/null 2>&1 || { echo "Sign in with gh auth login first." >&2; exit 1; }

echo "== Checks"
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
node crates/compacted/cart/check.mjs

echo "== Binaries"
targets=(
  "darwin-arm64 aarch64-apple-darwin"
  "darwin-x64 x86_64-apple-darwin"
  "linux-x64 x86_64-unknown-linux-musl"
  "linux-arm64 aarch64-unknown-linux-musl"
  "windows-x64 x86_64-pc-windows-gnu .exe"
)
dist="target/release-$version/dist"
rm -rf "target/release-$version" && mkdir -p "$dist"
for t in "${targets[@]}"; do
  read -r name target exe <<<"$t"
  rustup target add "$target" >/dev/null 2>&1
  if [ "$target" = aarch64-apple-darwin ]; then
    cargo build -q --locked --release -p compacted-cli --target "$target"
  else
    cargo zigbuild -q --locked --release -p compacted-cli --target "$target"
  fi
  cp "target/$target/release/compacted${exe:-}" "$dist/compacted-$name${exe:-}"
done
(cd "$dist" && shasum -a 256 compacted-* > SHA256SUMS && cat SHA256SUMS)

echo "== Smoke"
want="compacted $version"
check() { [ "$1" = "$want" ] || { echo "$2 printed '$1', not '$want'" >&2; exit 1; }; echo "$2: ok"; }
check "$("$dist/compacted-darwin-arm64" --version)" darwin-arm64
check "$(arch -x86_64 "$dist/compacted-darwin-x64" --version)" darwin-x64
if docker info >/dev/null 2>&1; then
  for a in x64:amd64 arm64:arm64; do
    check "$(docker run --rm --platform "linux/${a#*:}" -v "$PWD/$dist:/b:ro" alpine "/b/compacted-linux-${a%%:*}" --version)" "linux-${a%%:*}"
  done
else
  echo "Docker is not running: the Linux binaries are built but not run."
fi
echo "windows-x64: built, not run (needs Windows)."

echo "== npm packages"
out="target/release-$version/npm"
node npm/build.mjs "$version" "$dist" "$out"

echo "== Tag and GitHub release"
git rev-parse -q --verify "refs/tags/v$version" >/dev/null || git tag -a "v$version" -m "compacted $version"
git push -q origin "v$version"
gh release view "v$version" >/dev/null 2>&1 || gh release create "v$version" "$dist"/compacted-* "$dist/SHA256SUMS" \
  --title "compacted $version" --notes "Install with npx compacted, or see https://compacted.dev."

echo "== npm publish"
for p in "$out"/compacted-* "$out/compacted"; do
  name="$(basename "$p")"
  if npm view "$name@$version" version >/dev/null 2>&1; then echo "$name@$version: already published"; continue; fi
  npm publish "$p" --access public
done

echo "== Check npx"
for _ in $(seq 30); do
  ok=1
  for p in "$out"/compacted-* "$out/compacted"; do npm view "$(basename "$p")@$version" version >/dev/null 2>&1 || ok=0; done
  [ "$ok" = 1 ] && break
  sleep 10
done
tmp="$(mktemp -d)"
got="$(cd "$tmp" && npx -y "compacted@$version" --version | tail -1)"
rm -rf "$tmp"
check "$got" "npx compacted@$version"
echo "Released compacted $version."
