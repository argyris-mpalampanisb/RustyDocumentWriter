#!/usr/bin/env bash
# Local release builds: makes the Linux and Windows release files on this PC, so a release
# never waits for (or depends on) GitHub Actions runners. macOS is still built by
# .github/workflows/release.yml (linking for macOS needs Apple's SDK, licensed for Apple
# hardware only); a tag push now runs only that job there.
#
#   tools/release/release.sh build      Linux x64/arm64 (.tar.gz + AppImage) and Windows x64/arm64 (.zip)
#                                       into dist/v<version>/, each smoke-tested
#   tools/release/release.sh publish    upload dist/v<version>/* to the GitHub release v<version>
#                                       (created with generated notes if Actions hasn't made it yet)
#   tools/release/release.sh all        build, then publish
#   options: --check-only   show the tools found and what would be done; change nothing
#            --only a,b     build only these (linux-x64, linux-arm64, windows-x64, windows-arm64)
#            --no-smoke     skip the smoke tests (they need Wine and Podman)
#            --yes          publish without asking
#            --allow-dirty  build from uncommitted changes (test builds; never with publish)
#            --no-install   don't refresh this PC's own copy (by default a linux-x64 build is installed
#                           with tools/install-local.sh, so the installed app never lags behind a release)
#
# Release steps: bump the version in Cargo.toml, commit "Release x.y.z", tag vX.Y.Z, push main and
# the tag (Actions starts macOS), then `tools/release/release.sh all`.
#
# Output matches the CI files exactly (names, layout, licence notices): Linux binaries need
# glibc 2.35+ (cargo-zigbuild, like the Ubuntu 22.04 runners), Windows ones have the C runtime
# linked in (cargo-xwin + .cargo/config.toml). Archives are reproducible: file times are the
# commit time (SOURCE_DATE_EPOCH).
#
# Tools (user-level, no sudo): rustup targets x86_64/aarch64-unknown-linux-gnu and
# x86_64/aarch64-pc-windows-msvc; cargo install --locked cargo-zigbuild@0.24.1 cargo-xwin@0.24.2;
# cargo install --locked cargo-about@0.9.3 --features cli; pip3 install --user ziglang==0.17.1;
# mksquashfs, zip, gh; for smoke tests wine and podman (qemu-user-static for arm64).
# cargo-xwin downloads Microsoft's CRT + Windows SDK once (XWIN_ACCEPT_LICENSE=1 accepts their
# licence) into ~/.cache/cargo-xwin; the AppImage runtimes are cached in ~/.cache/rusty-release.
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
cd "$ROOT"

ARGS=("$@")
MODE=${1:-}
shift || true
CHECK_ONLY=0 SMOKE=1 YES=0 DIRTY=0 INSTALL=1 ONLY=""
while [ $# -gt 0 ]; do
    case "$1" in
        --check-only) CHECK_ONLY=1 ;;
        --no-smoke) SMOKE=0 ;;
        --yes) YES=1 ;;
        --allow-dirty) DIRTY=1 ;;
        --no-install) INSTALL=0 ;;
        --only) ONLY=${2:-}; shift ;;
        --only=*) ONLY=${1#--only=} ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
    shift
done
case "$MODE" in
    build|publish|all) ;;
    *) sed -n '2,18p' "$0" | sed 's/^# \{0,1\}//'; exit 2 ;;
esac

# Never max out the PC (the owner's #1 rule): builds run in a capped user scope (12 GB RAM,
# 8 CPUs' worth, low CPU and disk priority) with at most 8 compile jobs. The whole script is
# re-run inside the scope so cargo, zig, mksquashfs, Wine and Podman are all covered.
# --expand-environment=no: systemd-run would otherwise expand any $VAR in the arguments.
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-8}
if [ "$MODE" != publish ] && [ -z "${RDW_RELEASE_CAPPED:-}" ] && [ $CHECK_ONLY = 0 ] \
    && command -v systemd-run >/dev/null 2>&1; then
    export RDW_RELEASE_CAPPED=1
    exec systemd-run --user --scope --quiet --expand-environment=no \
        -p MemoryMax=12G -p CPUQuota=800% -- nice -n 10 ionice -c 3 "$0" "${ARGS[@]}"
fi

# Pinned like release.yml: AppImage type2-runtime 20251108 (SHA-256 as GitHub publishes them),
# and the Ubuntu 22.04 image (multi-arch index) the smoke tests run in = the oldest glibc we support.
RUNTIME_VERSION=20251108
RUNTIME_SHA_x86_64=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
RUNTIME_SHA_aarch64=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444
UBUNTU=docker.io/library/ubuntu@sha256:b000e69a50ff940390233025e7a337fb8469b509e2334fa4d018ac30f3e18cdb
CACHE=${XDG_CACHE_HOME:-$HOME/.cache}/rusty-release
TARGET_DIR=$ROOT/target/local-release
BINS=(rusty-document-writer rusty-document-writer-render rusty-document-writer-convert)
DOCS=(README.md LICENSE THIRD-PARTY-LICENSES.html assets/fonts/LICENSE-LiberationFonts-OFL.txt assets/dictionaries/README_el_GR.txt assets/dictionaries/README_en_US.txt)
ALL_TARGETS=(linux-x64 linux-arm64 windows-x64 windows-arm64)

VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
TAG=v$VERSION
OUT=$ROOT/dist/$TAG
export SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)

say() { printf '\033[1;36m==> %s\033[0m\n' "$*"; }
ok() { printf '    \033[32m✓\033[0m %s\n' "$*"; }
fail() { printf '\033[1;31mError: %s\033[0m\n' "$*" >&2; exit 1; }
have() { command -v "$1" >/dev/null 2>&1; }

wanted() {
    [ -z "$ONLY" ] && return 0
    [[ ",$ONLY," == *",$1,"* ]]
}
for t in ${ONLY//,/ }; do
    [[ " ${ALL_TARGETS[*]} " == *" $t "* ]] || fail "unknown target in --only: $t (use ${ALL_TARGETS[*]})"
done

# ------------------------------------------------------------------ checks
check_tools() {
    local missing=() t
    if [ "$MODE" != publish ]; then
        for t in cargo rustup cargo-zigbuild cargo-xwin cargo-about mksquashfs zip python3; do
            have "$t" || missing+=("$t")
        done
        python3 -m ziglang version >/dev/null 2>&1 || have zig || missing+=("zig (pip3 install --user ziglang==0.17.1)")
        local installed
        installed=$(rustup target list --installed)
        for t in x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-pc-windows-msvc aarch64-pc-windows-msvc; do
            grep -qx "$t" <<<"$installed" || missing+=("rustup target $t")
        done
        if [ $SMOKE = 1 ]; then
            have wine || missing+=("wine (or --no-smoke)")
            have podman || missing+=("podman (or --no-smoke)")
            [ -e /proc/sys/fs/binfmt_misc/qemu-aarch64 ] || missing+=("qemu-user-static binfmt for arm64 (or --no-smoke)")
        fi
    fi
    [ "$MODE" = build ] || have gh || missing+=("gh")
    if [ ${#missing[@]} -gt 0 ]; then
        printf 'Missing: %s\n' "${missing[@]}" >&2
        fail "install the tools above first (see the top of this script)"
    fi
    ok "tools found"
}

check_tree() {
    if [ -n "$(git status --porcelain --untracked-files=no)" ]; then
        [ $DIRTY = 1 ] && [ "$MODE" = build ] && { echo "    ! uncommitted changes (--allow-dirty): a test build, not for publishing"; return; }
        fail "the working tree has uncommitted changes: release builds come from a commit"
    fi
    ok "clean tree at $(git rev-parse --short HEAD), version $VERSION"
    if [ "$MODE" != build ]; then
        local tagged
        tagged=$(git rev-parse -q --verify "refs/tags/$TAG^{commit}" || true)
        [ -n "$tagged" ] || fail "tag $TAG doesn't exist: tag the release commit first"
        [ "$tagged" = "$(git rev-parse HEAD)" ] || fail "HEAD isn't $TAG: check out the tag (or the commit it's on)"
        git ls-remote --exit-code --tags origin "refs/tags/$TAG" >/dev/null || fail "$TAG isn't pushed yet: git push origin $TAG"
        ok "$TAG is HEAD and pushed"
    fi
}

# ------------------------------------------------------------------ building
licences() {
    # about.toml lists every release target, so one notice file serves all platforms.
    say "Third-party licence notices"
    cargo about generate --locked about.hbs -o THIRD-PARTY-LICENSES.html 2>/dev/null
    ok "THIRD-PARTY-LICENSES.html"
}

build_linux() { # $1 = x64|arm64
    local arch=$1 triple
    triple=$([ "$arch" = x64 ] && echo x86_64 || echo aarch64)-unknown-linux-gnu
    say "Linux $arch: cargo zigbuild ($triple, glibc 2.35)"
    cargo zigbuild --release --locked --target "$triple.2.35" --target-dir "$TARGET_DIR"
    local name=rusty-document-writer-linux-$arch stage
    stage=$(mktemp -d)
    mkdir -p "$stage/$name"
    for b in "${BINS[@]}"; do cp "$TARGET_DIR/$triple/release/$b" "$stage/$name/"; done
    cp "${DOCS[@]}" packaging/linux/rusty-document-writer.desktop "$stage/$name/"
    tar -C "$stage" --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$SOURCE_DATE_EPOCH" -czf "$OUT/$name.tar.gz" "$name"
    ok "$name.tar.gz"
    appimage "$arch" "$triple"
    rm -rf "$stage"
}

runtime() { # $1 = x86_64|aarch64: the pinned AppImage runtime, downloaded once
    local a=$1 sha f
    sha=$([ "$a" = x86_64 ] && echo $RUNTIME_SHA_x86_64 || echo $RUNTIME_SHA_aarch64)
    f=$CACHE/runtime-$a
    mkdir -p "$CACHE"
    if [ ! -f "$f" ]; then
        curl -fsSL -o "$f.part" "https://github.com/AppImage/type2-runtime/releases/download/$RUNTIME_VERSION/runtime-$a"
        mv "$f.part" "$f"
    fi
    echo "$sha  $f" | sha256sum -c --quiet - || fail "the cached AppImage runtime $f doesn't match its pinned SHA-256"
    echo "$f"
}

appimage() { # $1 = x64|arm64, $2 = triple. Same AppDir as release.yml; an AppImage is the
    # runtime followed by a SquashFS of the AppDir (what appimagetool writes, minus its
    # optional update/signature data, which our releases don't use).
    local arch=$1 triple=$2 a app doc rt out
    a=$([ "$arch" = x64 ] && echo x86_64 || echo aarch64)
    rt=$(runtime "$a")
    app=$(mktemp -d)/AppDir
    doc=$app/usr/share/doc/rusty-document-writer
    mkdir -p "$app/usr/bin" "$app/usr/share/applications" "$app/usr/share/icons/hicolor/256x256/apps" "$doc"
    for b in "${BINS[@]}"; do cp "$TARGET_DIR/$triple/release/$b" "$app/usr/bin/"; done
    install -m 755 packaging/linux/AppRun "$app/AppRun"
    cp packaging/linux/rusty-document-writer.desktop "$app/"
    cp packaging/linux/rusty-document-writer.desktop "$app/usr/share/applications/"
    cp packaging/linux/rusty-document-writer.png "$app/"
    cp packaging/linux/rusty-document-writer.png "$app/usr/share/icons/hicolor/256x256/apps/"
    ln -s rusty-document-writer.png "$app/.DirIcon"
    cp "${DOCS[@]}" "$doc/"
    out=$OUT/RustyDocumentWriter-$VERSION-$a.AppImage
    local fs
    fs=$(mktemp -u).squashfs
    mksquashfs "$app" "$fs" -root-owned -noappend -no-xattrs -comp zstd -b 1M -processors 8 -quiet -no-progress >/dev/null
    cat "$rt" "$fs" > "$out"
    chmod 755 "$out"
    rm -rf "$(dirname "$app")" "$fs"
    ok "$(basename "$out")"
}

build_windows() { # $1 = x64|arm64
    local arch=$1 triple
    triple=$([ "$arch" = x64 ] && echo x86_64 || echo aarch64)-pc-windows-msvc
    say "Windows $arch: cargo xwin ($triple, static CRT)"
    XWIN_ACCEPT_LICENSE=1 cargo xwin build --release --locked --target "$triple" --target-dir "$TARGET_DIR"
    local name=rusty-document-writer-windows-$arch stage
    stage=$(mktemp -d)
    for b in "${BINS[@]}"; do cp "$TARGET_DIR/$triple/release/$b.exe" "$stage/"; done
    cp "${DOCS[@]}" "$stage/"
    # Files at the root of the zip, like Compress-Archive "dist/$name/*" in CI.
    find "$stage" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +
    (cd "$stage" && TZ=UTC zip -qX "$OUT/$name.zip" $(ls | LC_ALL=C sort))
    rm -rf "$stage"
    ok "$name.zip"
}

# ------------------------------------------------------------------ smoke tests
# Each build converts a real document (tools/release/smoke.docx → PDF) on the platform it's for:
# Linux ones inside Ubuntu 22.04 (the oldest glibc we support; arm64 via qemu), Windows x64
# under Wine. Windows arm64 can't run here: its executables are checked to be ARM64 PE files.
smoke() {
    say "Smoke tests"
    local dir
    dir=$(mktemp -d)
    cp tools/release/smoke.docx "$dir/"
    for arch in x64 arm64; do
        wanted linux-$arch || continue
        local plat a
        plat=$([ "$arch" = x64 ] && echo amd64 || echo arm64)
        a=$([ "$arch" = x64 ] && echo x86_64 || echo aarch64)
        tar -C "$dir" -xzf "$OUT/rusty-document-writer-linux-$arch.tar.gz"
        local img=RustyDocumentWriter-$VERSION-$a.AppImage run
        cp "$OUT/$img" "$dir/"
        if [ "$arch" = x64 ]; then
            run="APPIMAGE_EXTRACT_AND_RUN=1 ./$img"
        else
            # qemu's binfmt rule rejects AppImages (their ELF header carries the "AI" magic in
            # bytes qemu requires to be zero), so open the image here and run its AppRun under
            # qemu; the runtime itself is the pinned one the x64 test just ran.
            unsquashfs -q -n -d "$dir/appimage-$arch" -o "$(stat -c %s "$(runtime "$a")")" "$dir/$img" >/dev/null
            run="./appimage-$arch/AppRun"
        fi
        podman run --rm --arch "$plat" -v "$dir:/w:Z" -w /w "$UBUNTU" sh -ec "
            ./rusty-document-writer-linux-$arch/rusty-document-writer-convert smoke.docx linux-$arch.pdf >/dev/null
            head -c 5 linux-$arch.pdf | grep -q '%PDF-'
            $run --convert smoke.docx appimage-$arch.pdf >/dev/null
            head -c 5 appimage-$arch.pdf | grep -q '%PDF-'" || fail "Linux $arch smoke test"
        ok "Linux $arch: tar.gz and AppImage convert a document on Ubuntu 22.04 ($a)"
    done
    if wanted windows-x64; then
        unzip -q -o "$OUT/rusty-document-writer-windows-x64.zip" -d "$dir/win-x64"
        (cd "$dir" && WINEDEBUG=-all timeout 300 wine win-x64/rusty-document-writer-convert.exe smoke.docx windows-x64.pdf >/dev/null 2>&1) || true
        head -c 5 "$dir/windows-x64.pdf" 2>/dev/null | grep -q '%PDF-' || fail "Windows x64 smoke test (Wine)"
        if x86_64-w64-mingw32-objdump -p "$dir/win-x64/rusty-document-writer.exe" 2>/dev/null | grep -qi 'vcruntime'; then
            fail "Windows x64 needs the Visual C++ runtime: the static CRT setting wasn't applied"
        fi
        ok "Windows x64: converts a document under Wine, no Visual C++ runtime needed"
    fi
    if wanted windows-arm64; then
        unzip -q -o "$OUT/rusty-document-writer-windows-arm64.zip" -d "$dir/win-arm64"
        for b in "${BINS[@]}"; do
            file "$dir/win-arm64/$b.exe" | grep -q 'ARM64' || fail "Windows arm64: $b.exe isn't an ARM64 executable"
        done
        ok "Windows arm64: ARM64 executables (can't run here)"
    fi
    rm -rf "$dir"
}

# ------------------------------------------------------------------ publishing
publish() {
    say "Publish to the GitHub release $TAG"
    local files=()
    for t in "${ALL_TARGETS[@]}"; do
        wanted "$t" || continue
        case $t in
            linux-x64) files+=("$OUT/rusty-document-writer-linux-x64.tar.gz" "$OUT/RustyDocumentWriter-$VERSION-x86_64.AppImage") ;;
            linux-arm64) files+=("$OUT/rusty-document-writer-linux-arm64.tar.gz" "$OUT/RustyDocumentWriter-$VERSION-aarch64.AppImage") ;;
            *) files+=("$OUT/rusty-document-writer-$t.zip") ;;
        esac
    done
    for f in "${files[@]}"; do [ -f "$f" ] || fail "missing $f: run the build first"; done
    local exists=0
    gh release view "$TAG" >/dev/null 2>&1 && exists=1
    printf '    %s\n' "${files[@]##*/}"
    if [ $CHECK_ONLY = 1 ]; then
        ok "would $([ $exists = 1 ] && echo "add these to the existing release" || echo "create the release (generated notes) with these") $TAG"
        return
    fi
    if [ $YES = 0 ]; then
        read -r -p "Upload these ${#files[@]} files to the public release $TAG? [y/N] " a
        [[ $a == [yY]* ]] || fail "not published"
    fi
    if [ $exists = 0 ]; then
        # Actions hasn't published macOS yet (or is unavailable): create it; its publish job adds macOS.
        gh release create "$TAG" --verify-tag --title "$TAG" --generate-notes
    fi
    gh release upload "$TAG" "${files[@]}" --clobber
    ok "uploaded; release: $(gh release view "$TAG" --json url --jq .url)"
    local n
    n=$(gh release view "$TAG" --json assets --jq '.assets | length')
    [ "$n" -ge 9 ] && ok "all $n release files are there" || echo "    $n of 9 files so far: macOS comes from the Actions run for $TAG (gh run list --workflow release.yml)"
}

# ------------------------------------------------------------------ main
say "RustyDocumentWriter $TAG: $MODE${ONLY:+ ($ONLY)}"
check_tools
check_tree
if [ $CHECK_ONLY = 1 ]; then
    if [ "$MODE" != publish ]; then
        for t in "${ALL_TARGETS[@]}"; do wanted "$t" && ok "would build $t into dist/$TAG/"; done
    fi
    [ "$MODE" = build ] || publish
    exit 0
fi
if [ "$MODE" != publish ]; then
    rm -rf "$OUT"
    mkdir -p "$OUT"
    licences
    wanted linux-x64 && build_linux x64
    wanted linux-arm64 && build_linux arm64
    wanted windows-x64 && build_windows x64
    wanted windows-arm64 && build_windows arm64
    # THIRD-PARTY-LICENSES.html is generated (it isn't tracked); leave the tree as it was.
    [ $SMOKE = 1 ] && smoke
    say "Built in dist/$TAG/"
    (cd "$OUT" && sha256sum -- * | sed 's/^/    /')
    if [ $INSTALL = 1 ] && wanted linux-x64 && [ "$(uname -m)" = x86_64 ]; then
        say "Installing linux-x64 on this PC (--no-install skips this)"
        "$ROOT/tools/install-local.sh" --from "$OUT/rusty-document-writer-linux-x64.tar.gz"
    fi
fi
[ "$MODE" = build ] || publish
