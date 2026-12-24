#!/usr/bin/env bash
# Time the documented first steps in a new, empty directory: obtain the command, check it,
# install it, write the sample and get the first answer. The clock stops when the answer
# equals the figures calculated independently from the sample's XML.
#
# Usage: bash scripts/onboard.sh ROUTE SOURCE VERSION [TARGET]
#   ROUTE    archive  the executable from a release archive, with no compiler on the path
#            wheel    the release wheel through pip in a new virtual environment
#            uvx      the release wheel through uv, with a cold cache
#            crate    the published package through cargo install
#   SOURCE   a directory of release files, or the https address that serves them
#   VERSION  the version the command must report
#   TARGET   a release target. The default is the one for this machine
#
# Standard output gets one line: route, target, seconds and the reported build.
set -euo pipefail
if (( $# < 3 || $# > 4 )); then
    sed -n '2,16p' "$0" >&2
    exit 2
fi
route=$1 source=$2 version=$3
case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) native=x86_64-unknown-linux-musl ;;
    Linux-aarch64 | Linux-arm64) native=aarch64-unknown-linux-musl ;;
    Darwin-arm64) native=aarch64-apple-darwin ;;
    Darwin-x86_64) native=x86_64-apple-darwin ;;
    MINGW*-x86_64 | MSYS*-x86_64) native=x86_64-pc-windows-msvc ;;
    *) native= ;;
esac
target=${4:-$native}
case "$target" in
    aarch64-apple-darwin) wheels='macosx_[0-9_]*_arm64' ;;
    x86_64-apple-darwin) wheels='macosx_[0-9_]*_x86_64' ;;
    aarch64-unknown-linux-musl) wheels='[a-z0-9_.]*musllinux_[0-9_]*_aarch64' ;;
    x86_64-unknown-linux-musl) wheels='[a-z0-9_.]*musllinux_[0-9_]*_x86_64' ;;
    x86_64-pc-windows-msvc) wheels='win_amd64' ;;
    *) echo "No release target for this machine. Name one as the fourth argument." >&2; exit 2 ;;
esac
case "$source" in
    https://*) ;;
    *) source=$(cd "$source" && pwd) ;;
esac

# Find the tools each route starts from before the search path is narrowed.
tool() {
    command -v "$1" || { echo "The $route route needs $1" >&2; exit 2; }
}
case "$route" in
    archive) ;;
    wheel)
        case "$(uname -s)" in
            MINGW* | MSYS*) python=$(tool python) ;;
            *) python=$(tool python3) ;;
        esac
        ;;
    uvx) uv=$(tool uv) ;;
    crate) cargo=$(tool cargo) ;;
    *) echo "Unknown route $route" >&2; exit 2 ;;
esac
# A download tool can live outside the narrowed path, as it does in Git's shell on Windows.
case "$source" in
    https://*) curl=$(tool curl) ;;
esac
case "$(uname -s)" in
    MINGW* | MSYS*) plain=/usr/bin:/bin:/mingw64/bin ;;
    *) plain=/usr/bin:/bin ;;
esac

clock() {
    perl -MTime::HiRes=time -e 'printf "%.3f\n", time'
}

fetch() {
    case "$source" in
        https://*)
            "$curl" -q --proto '=https' --proto-redir '=https' -fsSL --retry 3 --max-time 300 \
                -o "$1" "$source/$1"
            # Some builds of curl report success for a failed transfer when retries are on.
            [[ -s "$1" ]] || { echo "Could not download $source/$1" >&2; exit 1; }
            ;;
        *) cp "$source/$1" "$1" ;;
    esac
}

# Compare one file with the published checksum. Exactly one line must describe it.
checked() {
    grep -F "  $1" SHA256SUMS > "$1.sha256"
    [[ $(wc -l < "$1.sha256") -eq 1 ]]
    if command -v sha256sum > /dev/null; then
        sha256sum --check --quiet "$1.sha256"
    else
        shasum -a 256 --check --quiet "$1.sha256"
    fi
}

work=$(mktemp -d)
cd "$work"
iati=(iati)
start=$(clock)
case "$route" in
    archive)
        PATH=$plain
        case "$target" in
            *windows*) file="iati-$version-$target.zip" ;;
            *) file="iati-$version-$target.tar.gz" ;;
        esac
        fetch SHA256SUMS
        fetch "$file"
        checked "$file"
        case "$file" in
            *.zip)
                # Windows carries a tar that reads zip archives, and a new machine has no
                # unzip. Git's shell puts its own tar first, so name the system one.
                windows=${SYSTEMROOT:-${WINDIR:-}}
                if [[ -n "$windows" ]]; then
                    "$(cygpath -u "$windows")/System32/tar.exe" -xf "$file"
                else
                    unzip -q "$file"
                fi
                ;;
            *) tar -xzf "$file" ;;
        esac
        PATH="$work/iati-$version-$target:$PATH"
        ;;
    wheel | uvx)
        fetch SHA256SUMS
        file=$(sed -n "s/^[0-9a-f]\{64\}  \(iati_cli-$version-py3-none-$wheels\.whl\)\$/\1/p" SHA256SUMS)
        [[ -n "$file" ]] || { echo "The checksums list no wheel for $target" >&2; exit 1; }
        fetch "$file"
        checked "$file"
        if [[ $route == wheel ]]; then
            PATH=$plain
            "$python" -m venv env
            if [[ -d env/Scripts ]]; then bin=env/Scripts; else bin=env/bin; fi
            "$bin/python" -m pip install --quiet --disable-pip-version-check --no-index "./$file"
            PATH="$work/$bin:$PATH"
        else
            export UV_CACHE_DIR="$work/uv-cache"
            iati=("$uv" tool run --quiet --no-index --from "./$file" iati)
        fi
        ;;
    crate)
        "$cargo" install --quiet --locked --root "$work/root" --version "=$version" iati-cli
        PATH="$work/root/bin:$plain"
        ;;
esac
if [[ $route == archive || $route == wheel ]] && { command -v cargo || command -v rustc; } > /dev/null; then
    echo "A compiler is on the search path" >&2
    exit 1
fi
"${iati[@]}" sample demo > /dev/null
"${iati[@]}" totals demo --type 3 --format csv > answer.csv 2> answer.err
printf '%s\n' type,period,currency,transactions,amount \
    3,2017,CNY,2,350070 3,2017,GBP,1,800 3,2019,USD,1,75 3,2020,GBP,2,200 3,2020,USD,3,460 > expected.csv
cmp expected.csv answer.csv
finish=$(clock)

# Outside the clock: the build is the expected one, and an export of the sample verifies.
build=$("${iati[@]}" --version)
case "$build" in
    "iati $version ("*")") ;;
    *) echo "The command reports $build, expected version $version" >&2; exit 1 ;;
esac
"${iati[@]}" export demo --out iati-data --quiet
"${iati[@]}" verify iati-data > /dev/null
printf '%s\t%s\t%s\t%s\n' "$route" "$target" \
    "$(perl -e 'printf "%.2f", $ARGV[1] - $ARGV[0]' "$start" "$finish")" "$build"
