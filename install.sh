#!/bin/sh
set -eu

repository="https://github.com/psychedelicdevx/khipu"
folder="${KHIPU_INSTALL:-$HOME/.local/bin}"
version="${1:-latest}"

stop() {
    echo "error: $1" >&2
    exit 1
}

case "$(uname -s)" in
    Darwin) system=apple-darwin ;;
    Linux) system=unknown-linux-gnu ;;
    *) stop "there is no khipu to download for $(uname -s); build it with: cargo install --git $repository" ;;
esac
case "$(uname -m)" in
    arm64 | aarch64) processor=aarch64 ;;
    x86_64 | amd64) processor=x86_64 ;;
    *) stop "there is no khipu to download for $(uname -m); build it with: cargo install --git $repository" ;;
esac
if [ "$system" = unknown-linux-gnu ] && ls /lib/ld-musl-* >/dev/null 2>&1; then
    stop "this Linux uses musl, and the download needs glibc; build it with: cargo install --git $repository"
fi

name="khipu-$processor-$system.tar.gz"
if [ "$version" = latest ]; then
    from="${KHIPU_FROM:-$repository/releases/latest/download}"
else
    from="${KHIPU_FROM:-$repository/releases/download/$version}"
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM

fetch() {
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL "$1" -o "$2"
    elif command -v wget >/dev/null 2>&1; then
        wget -q "$1" -O "$2"
    else
        stop "curl or wget is needed to download khipu"
    fi
}

echo "downloading $from/$name"
fetch "$from/$name" "$work/$name" || stop "could not download $from/$name"
fetch "$from/$name.sha256" "$work/$name.sha256" || stop "could not download $from/$name.sha256"

wanted="$(cut -d ' ' -f 1 "$work/$name.sha256")"
if command -v sha256sum >/dev/null 2>&1; then
    got="$(sha256sum "$work/$name" | cut -d ' ' -f 1)"
else
    got="$(shasum -a 256 "$work/$name" | cut -d ' ' -f 1)"
fi
[ -n "$wanted" ] && [ "$wanted" = "$got" ] || stop "$name is damaged: its SHA-256 is $got, not $wanted"

tar -xzf "$work/$name" -C "$work" khipu
"$work/khipu" --version >/dev/null || stop "the khipu that was downloaded does not start here"
mkdir -p "$folder"
mv "$work/khipu" "$folder/.khipu.$$"
mv "$folder/.khipu.$$" "$folder/khipu"

echo "installed $("$folder/khipu" --version) as $folder/khipu"
case ":$PATH:" in
    *":$folder:"*) ;;
    *) echo "add it to your PATH with: export PATH=\"$folder:\$PATH\"" ;;
esac
