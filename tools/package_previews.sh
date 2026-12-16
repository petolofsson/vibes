#!/usr/bin/env bash
# Package the two Linux binaries separately. Include only explicitly named files.
set -euo pipefail

[[ $(uname -sm) == 'Linux x86_64' ]]
mkdir -p target/previews/{player,spotify}
stage=$(mktemp -d target/previews/stage.XXXXXXXX)
trap 'rm -rf -- "$stage"' EXIT
git rev-parse HEAD > "$stage/COMMIT"
rustc -Vv > "$stage/RUSTC"
cp -R docs/licenses "$stage/"
target/release/vibes --no-config doctor --json | grep -q '"network":"skipped"'
target/release/examples/spotify --help | grep -q -- '--check-live'

package() {
    local group=$1 binary=$2 readme=$3 name
    name=$(basename "$binary")
    install -m 755 "$binary" "$stage/$name"
    cp "$readme" "$stage/README.md"
    tar -C "$stage" -czf "target/previews/$group/$name.tar.gz" "$name" README.md COMMIT RUSTC licenses
    (
        cd "target/previews/$group"
        sha256sum "$name.tar.gz" > SHA256SUMS
        sha256sum --check SHA256SUMS
    )
}

package player target/release/vibes README.md
package spotify target/release/examples/spotify docs/spotify-tester.md
