#!/usr/bin/env bash
set -euo pipefail

# Hosted runners can lose the connection partway through either large clone.
retry() {
    local delay
    for delay in 5 15 30; do
        "$@" && return 0
        echo "::warning::Git transfer failed, retrying in ${delay}s"
        sleep "$delay"
    done
    "$@"
}

case "${1:-}" in
    ladybird)
        retry git submodule update --init --recursive --depth=1 -- vendor/ladybird
        ;;
    vcpkg)
        # Match tools/elaris_cli/common.py for a submodule checkout. Leave
        # baseline selection and bootstrap to Ladybird's build_vcpkg.py.
        root=.git/modules/Build/vcpkg-release
        if [[ ! -d "$root" ]]; then
            retry git clone https://github.com/microsoft/vcpkg.git "$root"
        fi
        ;;
    *) exit 2 ;;
esac
