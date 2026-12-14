#!/bin/sh
# Make the per-system helper downloads that the extension's "install the helper" page fetches from the
# helper's GitHub release: timffle-helper-windows-{x64,arm64,x86}.exe, timffle-helper-macos-{arm64,x64}.pkg,
# timffle-helper-linux-{x64,arm64}.tar.gz, LICENSES.txt and SHA256SUMS.txt.
#
# Two stages, because the macOS packages are signed and notarized on a Mac in between:
#   GO=/path/to/go timffle/scripts/package-helper-installers.sh compile [BUILD_DIR]
#       cross-compiles the helper into BUILD_DIR/installers-bin and prints the Mac step;
#   (on a Mac) timffle/helper/macos/build-pkg.sh <copy of installers-bin> <NEW macos-pkg-dir>
#       signs the darwin binaries, builds, notarizes and staples the two .pkg files;
#   GO=/path/to/go timffle/scripts/package-helper-installers.sh package <macos-pkg-dir> [BUILD_DIR]
#       copies <macos-pkg-dir>/signed/darwin-*/timffle-socket-helper over installers-bin/darwin-*/ (so the
#       release ZIP's helper/bin and the package payload are the same signed bytes; the only files this
#       script ever overwrites) and writes the downloads to BUILD_DIR/installers.
#   BUILD_DIR defaults to timffle/build (git-ignored).
#   GO        go binary to use (default: go from PATH; Go 1.27 or newer, see helper/go.mod)
#
# compile refuses an existing installers-bin; package refuses an existing installers (the packager never
# overwrites) and needs the installers-bin that compile made. The Windows and Linux files are cross-compiled
# only, not signed; the macOS packages carry the signatures build-pkg.sh made. Nothing is uploaded by this
# script; publishing the files is a separate step. package-installers.py deletes the output again if it
# carries this machine's home directory or user name.
set -eu

ROOT=$(cd "$(dirname "$0")/.." && pwd)

die() { echo "package-helper-installers: $*" >&2; exit 1; }
usage() { die "Usage: package-helper-installers.sh compile [BUILD_DIR] | package <macos-pkg-dir> [BUILD_DIR]"; }

[ "$#" -ge 1 ] || usage
STAGE=$1
shift
case "$STAGE" in
  compile)
    [ "$#" -le 1 ] || usage
    BUILD=${1:-$ROOT/build}
    ;;
  package)
    [ "$#" -ge 1 ] && [ "$#" -le 2 ] || usage
    PKGS=$1
    BUILD=${2:-$ROOT/build}
    ;;
  *) usage ;;
esac
BIN=$BUILD/installers-bin
OUT=$BUILD/installers
command -v python3 >/dev/null 2>&1 || die "python3 is required"

if [ "$STAGE" = compile ]; then
  [ ! -e "$BIN" ] && [ ! -L "$BIN" ] || die "$BIN already exists; remove it first (the helper build never overwrites)"
  [ ! -e "$OUT" ] && [ ! -L "$OUT" ] || die "$OUT already exists; the packager never overwrites"
  mkdir -p "$BUILD"

  echo "== Cross-compiling the helper =="
  INCLUDE_LINUX_ARM64=1 GO=${GO:-go} "$ROOT/helper/build.sh" "$BIN"

  echo
  echo "Helper build: $BIN"
  echo "Next, on a Mac with the Developer ID certificates and the notarytool profile in its login keychain:"
  echo "  1. copy $BIN/darwin-arm64 and $BIN/darwin-amd64 into one directory <bin> there"
  echo "  2. run  timffle/helper/macos/build-pkg.sh <bin> <NEW out>"
  echo "  3. copy that <out> directory back here, then run"
  echo "     GO=${GO:-go} $0 package <out> $BUILD"
  exit 0
fi

[ -d "$BIN" ] || die "$BIN is missing; run '$0 compile $BUILD' first"
[ ! -e "$OUT" ] && [ ! -L "$OUT" ] || die "$OUT already exists; the packager never overwrites"
[ -d "$PKGS" ] || die "$PKGS is not a directory (the output of helper/macos/build-pkg.sh)"

echo "== Taking the signed macOS binaries into the build =="
for target in darwin-arm64 darwin-amd64; do
  signed="$PKGS/signed/$target/timffle-socket-helper"
  [ -f "$signed" ] && [ ! -L "$signed" ] || die "$signed is missing (build-pkg.sh writes it)"
  [ -d "$BIN/$target" ] || die "$BIN/$target is missing"
  cp "$signed" "$BIN/$target/timffle-socket-helper"
  chmod 755 "$BIN/$target/timffle-socket-helper"
  echo "$BIN/$target/timffle-socket-helper <- $signed"
done

echo "== Packaging the downloads =="
GO_LICENSE=$("${GO:-go}" env GOROOT)/LICENSE python3 -I "$ROOT/helper/package-installers.py" "$BIN" "$PKGS" "$OUT"

echo
echo "Helper downloads: $OUT"
ls -l "$OUT"
echo
cat "$OUT/SHA256SUMS.txt"
