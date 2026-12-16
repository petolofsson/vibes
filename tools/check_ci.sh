#!/usr/bin/env bash
# Linux x86_64 GitHub runners. Verify release archives before running any tools.
set -euo pipefail

tools=$(mktemp -d)
fetch_tool() {
    local url=$1 checksum=$2 member=$3
    curl -fsSL --retry 3 --proto '=https' --proto-redir '=https' "$url" -o "$tools/archive"
    echo "$checksum  $tools/archive" | sha256sum --check
    tar -xOzf "$tools/archive" "$member" > "$tools/${member##*/}"
    chmod 700 "$tools/${member##*/}"
}

fetch_tool https://github.com/rhysd/actionlint/releases/download/v1.7.12/actionlint_1.7.12_linux_amd64.tar.gz \
    8aca8db96f1b94770f1b0d72b6dddcb1ebb8123cb3712530b08cc387b349a3d8 actionlint
fetch_tool https://github.com/rustsec/rustsec/releases/download/cargo-audit/v0.23.0/cargo-audit-x86_64-unknown-linux-musl-v0.23.0.tgz \
    4f01c74ed84b2dffd0b1d37012a62cdf2a92c96e25bdf8eec7fcc0d4d3eb7811 cargo-audit-x86_64-unknown-linux-musl-v0.23.0/cargo-audit
fetch_tool https://github.com/EmbarkStudios/cargo-deny/releases/download/0.22.3/cargo-deny-0.22.3-x86_64-unknown-linux-musl.tar.gz \
    f035cdae94653ba549241b4ef9e442b35649e9f7f5c1ee462381571763a9ff8c cargo-deny-0.22.3-x86_64-unknown-linux-musl/cargo-deny

"$tools/actionlint"
"$tools/cargo-audit" audit
"$tools/cargo-deny" --locked check
