#!/usr/bin/env bash
# Install (or refresh) the regular RustyDocumentWriter on this PC: ~/.local/opt/RustyDocumentWriter,
# the commands in ~/.local/bin and the menu entry. The Dictation preview has its own script
# (tools/dictation/install-local.sh, on the local `dictation` branch) and is never touched here.
#
#   tools/install-local.sh                  build this checkout (release, default features) and install it
#   tools/install-local.sh --from X.tar.gz  install a release archive (release.sh does this after a build)
#   tools/install-local.sh --check-only     show what is installed and what would be installed; change nothing
#
# The previous install is kept as ~/.local/opt/RustyDocumentWriter.prev (an older .prev goes to the Trash).
# BUILD-INFO.txt in the install folder says which version/commit is installed (the app has no --version).
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"

DEST="$HOME/.local/opt/RustyDocumentWriter"
PREV="$DEST.prev"
BIN="$HOME/.local/bin"
DESKTOP="$HOME/.local/share/applications/rusty-document-writer.desktop"
BINS=(rusty-document-writer rusty-document-writer-convert rusty-document-writer-render)
DOCS=(LICENSE LICENSE-LiberationFonts-OFL.txt README.md README_en_US.txt README_el_GR.txt THIRD-PARTY-LICENSES.html)

FROM="" CHECK_ONLY=0
while [ $# -gt 0 ]; do
    case "$1" in
        --from) FROM=${2:?--from needs a .tar.gz}; shift ;;
        --from=*) FROM=${1#--from=} ;;
        --check-only) CHECK_ONLY=1 ;;
        -h|--help) sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
    shift
done

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
COMMIT=$(git rev-parse --short HEAD)
DIRTY=""; [ -n "$(git status --porcelain --untracked-files=no)" ] && DIRTY=" + uncommitted changes"
SOURCE=${FROM:-"this checkout ($(git branch --show-current) $COMMIT$DIRTY)"}

echo "Installed now: $(head -1 "$DEST/BUILD-INFO.txt" 2>/dev/null || { [ -e "$DEST" ] && echo "unknown build (before BUILD-INFO.txt)"; } || echo none)"
echo "Would install: v$VERSION from $SOURCE"
[ $CHECK_ONLY = 1 ] && exit 0

# The source folder with the binaries (and docs, when they exist).
if [ -n "$FROM" ]; then
    [ -f "$FROM" ] || { echo "no such archive: $FROM" >&2; exit 1; }
    tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
    tar -xzf "$FROM" -C "$tmp"
    SRC=$(find "$tmp" -mindepth 1 -maxdepth 1 -type d | head -1)
else
    # Default features only: a `dictation` build in target/ must never land in the regular copy.
    # The user's hardware rule: never max out the machine.
    systemd-run --user --scope -q --expand-environment=no -p MemoryMax=12G -p CPUQuota=800% \
        nice -n 10 ionice -c 3 cargo build --release -j8 --locked --bins
    SRC=$(mktemp -d); trap 'rm -rf "$SRC"' EXIT
    for b in "${BINS[@]}"; do cp target/release/"$b" "$SRC/"; done
    for d in "${DOCS[@]}"; do [ -f "$d" ] && cp "$d" "$SRC/"; done
fi
for b in "${BINS[@]}"; do [ -x "$SRC/$b" ] || { echo "missing $b in $SOURCE" >&2; exit 1; }; done

# Keep the current install as .prev (one generation; an older .prev goes to the Trash, restorable).
if [ -d "$DEST" ]; then
    [ -e "$PREV" ] && gio trash -- "$PREV"
    cp -a "$DEST" "$PREV"
fi
mkdir -p "$DEST" "$BIN" "$(dirname "$DESKTOP")"
# Each file via .new + rename: a running editor keeps its old binary, the next start gets the new one.
for b in "${BINS[@]}"; do
    install -m 755 "$SRC/$b" "$DEST/$b.new" && mv -f "$DEST/$b.new" "$DEST/$b"
    ln -sfn "$DEST/$b" "$BIN/$b"
done
for d in "${DOCS[@]}"; do
    [ -f "$SRC/$d" ] && install -m 644 "$SRC/$d" "$DEST/$d.new" && mv -f "$DEST/$d.new" "$DEST/$d"
done
printf 'v%s from %s, installed %s\n' "$VERSION" "$SOURCE" "$(date '+%Y-%m-%d %H:%M')" > "$DEST/BUILD-INFO.txt.new"
mv -f "$DEST/BUILD-INFO.txt.new" "$DEST/BUILD-INFO.txt"

# Menu entry + file associations: only created when missing (an existing one is the user's).
if [ ! -e "$DESKTOP" ]; then
    cat > "$DESKTOP" <<EOF
[Desktop Entry]
Type=Application
Name=RustyDocumentWriter
Comment=Word processor with faithful DOCX layout
Exec=$DEST/rusty-document-writer %f
Terminal=false
Categories=Office;WordProcessor;
MimeType=application/vnd.openxmlformats-officedocument.wordprocessingml.document;application/vnd.openxmlformats-officedocument.wordprocessingml.template;application/vnd.ms-word.document.macroEnabled.12;application/vnd.ms-word.template.macroEnabled.12;application/msword;application/vnd.oasis.opendocument.text;application/rtf;text/rtf;
Icon=rusty-document-writer
EOF
    update-desktop-database "$(dirname "$DESKTOP")" 2>/dev/null || true
fi

# Smoke test: with no arguments the converter prints its usage (and exits 2, so don't let pipefail see it).
usage=$("$DEST/rusty-document-writer-convert" 2>&1 || true)
[[ "$usage" == usage:* ]] || { echo "the installed converter doesn't start" >&2; exit 1; }
echo "Installed: $(cat "$DEST/BUILD-INFO.txt")"
echo "Previous install kept in $PREV"
