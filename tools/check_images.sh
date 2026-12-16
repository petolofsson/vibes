#!/usr/bin/env bash
# Run against cached official amd64 images. Only the standard Debian and Ubuntu
# containers need network access, to install the runtime library from apt.
set -euo pipefail

if [[ $# -lt 2 || ! -x $1 || ! -x $2 ]]; then
    echo "Usage: bash tools/check_images.sh PATH_TO_MINIMAL PATH_TO_STANDARD [IMAGE ...]" >&2
    exit 2
fi

smoke='
    head -n 1 /etc/os-release
    getconf GNU_LIBC_VERSION
    export HOME=/tmp/check-vibes
    mkdir -m 700 "$HOME"
    report=$(vibes --no-config doctor --json)
    printf "%s\n" "$report" | grep -q "\"network\":\"skipped\""
    vibes --no-config setup --json >/dev/null
    vibes config init
    vibes config check
    report=$(vibes --json search night)
    printf "%s\n" "$report" | grep -q "\"source\":\"demo\""
'

images=(debian:13-slim ubuntu:22.04 ubuntu:24.04 ubuntu:26.04 archlinux:base)
if (( $# > 2 )); then
    images=("${@:3}")
fi
for image in "${images[@]}"; do
    for build in minimal standard; do
        printf '\n%s %s\n' "$image" "$build"
        binary=$1
        if [[ $build == standard ]]; then
            binary=$2
        fi
        opts=(--rm --pull=never --security-opt=no-new-privileges
              -v "$(realpath "$binary"):/usr/local/bin/vibes:ro")
        if [[ $build == minimal || $image == archlinux:* || $image == cachyos/cachyos:* ]]; then
            docker run "${opts[@]}" --network=none --user=65534:65534 --cap-drop=ALL \
                "$image" sh -ec "$smoke"
        else
            docker run "${opts[@]}" "$image" sh -ec '
                apt-get -o Acquire::Retries=1 -o Acquire::http::Timeout=15 update -qq --error-on=any
                DEBIAN_FRONTEND=noninteractive apt-get install -qq --no-install-recommends libdbus-1-3 >/dev/null
                dpkg-query -W libdbus-1-3
                exec setpriv --reuid=65534 --regid=65534 --clear-groups sh -ec "$1"
            ' check "$smoke"
        fi
    done
done
