#!/usr/bin/env bash
# Kinetix Server - Copyright (C) 2026 Lucas Giovanni
# SPDX-License-Identifier: GPL-2.0-only
#
# Gathers what people download into a folder, after a release build.
# Usage: packaging/package.sh <commit> <folder>
set -euo pipefail
commit=$1
out=$2
cd "$(dirname "$0")/.."

mkdir -p "$out"
if [ -f target/release/kinetix-server.exe ]; then
    program=kinetix-server.exe
    cp packaging/iniciar.bat "$out/"
else
    program=kinetix-server
fi
cp "target/release/$program" "$out/"
cp -r data LICENSE AUTHORS config.example.toml packaging/LEIA-ME.txt "$out/"

# The GPL asks for the way to the source of this very build.
cat > "$out/VERSAO.txt" <<EOF
Commit: $commit
Código-fonte: https://github.com/lucasgiovannibr/kinetix-server/tree/$commit
EOF

# Libraries ask that their notices go along with the program.
libraries=$(mktemp -d)
trap 'rm -rf "$libraries"' EXIT
cargo vendor --locked --quiet "$libraries/vendor" > /dev/null
(
    cd "$libraries/vendor"
    find . -type f \( -iname 'LICEN[SC]E*' -o -iname 'COPYING*' -o -iname 'COPYRIGHT*' -o -iname 'NOTICE*' \) \
        ! -name '*.rs' | LC_ALL=C sort | while IFS= read -r file; do
        printf '\n======== %s ========\n\n' "${file#./}"
        cat "$file"
    done
) > "$out/LICENCAS-DE-TERCEIROS.txt"

# It has to start here, and to stop for the lack of a configuration.
empty=$(mktemp -d)
said=$("$out/$program" "$empty/config.toml" 2>&1) && exit 1
rm -rf "$empty"
grep -q "could not read .*config.toml" <<< "$said" || { echo "$said"; exit 1; }
