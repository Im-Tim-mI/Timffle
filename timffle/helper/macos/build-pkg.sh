#!/bin/sh
# Make the two macOS helper downloads (timffle-helper-macos-{arm64,x64}.pkg) on a Mac: sign the
# cross-compiled helper binaries with a Developer ID Application certificate, wrap each one in a
# per-user installer package signed with a Developer ID Installer certificate, notarize and staple.
#
# Usage: timffle/helper/macos/build-pkg.sh <helper-bin-dir> <NEW-output-dir>
#   <helper-bin-dir>   what helper/build.sh made (darwin-arm64/ and darwin-amd64/ are used)
#   <NEW-output-dir>   must not exist; gets the two .pkg files, signed/<target>/timffle-socket-helper
#                      (the signed binaries: copy them over <helper-bin-dir>/darwin-*/ before
#                      package.py and package-installers.py, so every copy is the same bytes) and
#                      SHA256SUMS.txt for these files.
# Environment:
#   TIMFFLE_SIGN_APP        Developer ID Application identity (default: the only one in the keychain)
#   TIMFFLE_SIGN_INSTALLER  Developer ID Installer identity (default: the only one in the keychain)
#   TIMFFLE_NOTARY_PROFILE  notarytool keychain profile (default: timffle); "none" skips notarization
#                           and stapling, which makes a test build that Gatekeeper will refuse.
#
# Why a package: a browser download has no executable bit, and a bare notarized executable cannot
# carry its notarization ticket (Gatekeeper then shows "Apple could not verify" even when the
# ticket exists). A .pkg can be stapled, installs into the user's home folder without an
# administrator password (enable_currentUserHome) and runs its postinstall script as that user.
# The payload is a copy of the helper in ~/Library/Application Support/TimffleSocketHelperInstaller/;
# the postinstall script runs that copy with --install, which is exactly what double-clicking the
# old zip download did (the helper refuses a TimffleSocketHelper folder it did not create itself,
# so the payload must not be placed there). Nothing is uploaded by this script.
set -eu

die() { echo "build-pkg: $*" >&2; exit 1; }
[ "$#" -eq 2 ] || die "Usage: build-pkg.sh <helper-bin-dir> <NEW-output-dir>"
[ "$(uname -s)" = Darwin ] || die "runs on macOS only (pkgbuild, productbuild, codesign, notarytool)"
for tool in codesign pkgbuild productbuild pkgutil xcrun shasum python3; do
  command -v "$tool" >/dev/null 2>&1 || die "$tool is required"
done
HERE=$(cd "$(dirname "$0")" && pwd)
HELPER=$(dirname "$HERE")
BIN=$1
OUT=$2
[ -d "$BIN/darwin-arm64" ] && [ -d "$BIN/darwin-amd64" ] || die "$BIN lacks darwin-arm64/ or darwin-amd64/ (run helper/build.sh first)"
[ ! -e "$OUT" ] && [ ! -L "$OUT" ] || die "$OUT already exists; this script never overwrites"
case "$OUT" in /*) ;; *) OUT=$(pwd)/$OUT ;; esac

VERSION=$(sed -n 's/^const version = "\([0-9][0-9.]*\)"$/\1/p' "$HELPER/main.go")
[ -n "$VERSION" ] || die "cannot read the helper version from main.go"
identity() {
  # $1: certificate kind; prints the single matching identity or fails.
  found=$(security find-identity -v -p "$2" | sed -n "s/.*\"\($1: [^\"]*\)\".*/\1/p" | sort -u)
  [ -n "$found" ] || die "no \"$1\" identity in the keychain"
  [ "$(printf '%s\n' "$found" | wc -l)" -eq 1 ] || die "several \"$1\" identities; set the variable explicitly"
  printf '%s' "$found"
}
APP=${TIMFFLE_SIGN_APP:-$(identity "Developer ID Application" codesigning)}
INSTALLER=${TIMFFLE_SIGN_INSTALLER:-$(identity "Developer ID Installer" basic)}
PROFILE=${TIMFFLE_NOTARY_PROFILE:-timffle}
IDENTIFIER=com.timffle.socket-helper
PAYLOAD_DIR="Library/Application Support/TimffleSocketHelperInstaller"

mkdir -m 700 "$OUT"
WORK=$(mktemp -d "${TMPDIR:-/tmp}/timffle-pkg.XXXXXX")
trap 'rm -rf "$WORK"' EXIT

for target in darwin-arm64:macos-arm64:arm64 darwin-amd64:macos-x64:x86_64; do
  source=${target%%:*}
  rest=${target#*:}
  name=${rest%%:*}
  arch=${rest#*:}
  echo "== $name (helper $VERSION, $arch) =="
  mkdir -p "$OUT/signed/$source"
  signed="$OUT/signed/$source/timffle-socket-helper"
  cp "$BIN/$source/timffle-socket-helper" "$signed"
  chmod 755 "$signed"
  codesign --force --timestamp --options runtime --sign "$APP" "$signed"
  codesign --verify --strict "$signed"
  codesign -dv "$signed" 2>&1 | grep -q 'flags=0x10000(runtime)' || die "hardened runtime flag missing on $name"

  stage="$WORK/$name"
  mkdir -p "$stage/root/$PAYLOAD_DIR" "$stage/scripts"
  cp "$signed" "$stage/root/$PAYLOAD_DIR/timffle-socket-helper"
  chmod 755 "$stage/root/$PAYLOAD_DIR/timffle-socket-helper"
  cat > "$stage/scripts/postinstall" <<EOF
#!/bin/sh
# Home-folder package: Installer runs this as the user who installs; \$2 is that home folder.
# The helper installs itself for that user (same as running the download without arguments).
exec "\$2/$PAYLOAD_DIR/timffle-socket-helper" --install
EOF
  chmod 755 "$stage/scripts/postinstall"
  pkgbuild --quiet --root "$stage/root" --scripts "$stage/scripts" --identifier "$IDENTIFIER" \
    --version "$VERSION" --install-location / "$stage/component.pkg"
  cat > "$stage/distribution.xml" <<EOF
<?xml version="1.0" encoding="utf-8"?>
<installer-gui-script minSpecVersion="2">
  <title>Timffle 連線小幫手 $VERSION / Timffle socket helper $VERSION</title>
  <options customize="never" require-scripts="true" hostArchitectures="$arch"/>
  <domains enable_currentUserHome="true" enable_localSystem="false" enable_anywhere="false"/>
  <choices-outline><line choice="default"><line choice="helper"/></line></choices-outline>
  <choice id="default"/>
  <choice id="helper" visible="false"><pkg-ref id="$IDENTIFIER"/></choice>
  <pkg-ref id="$IDENTIFIER" version="$VERSION" onConclusion="none">component.pkg</pkg-ref>
</installer-gui-script>
EOF
  pkg="$OUT/timffle-helper-$name.pkg"
  productbuild --quiet --distribution "$stage/distribution.xml" --package-path "$stage" \
    --sign "$INSTALLER" --timestamp "$pkg"
  pkgutil --check-signature "$pkg" | grep -q 'signed by a developer certificate issued by Apple for distribution' \
    || die "$pkg is not signed with a Developer ID Installer certificate"

  # The package must carry exactly the signed binary and the one script, nothing else.
  pkgutil --expand-full "$pkg" "$stage/expanded"
  cmp -s "$stage/expanded/component.pkg/Payload/$PAYLOAD_DIR/timffle-socket-helper" "$signed" || die "payload differs from the signed binary"
  [ "$(cd "$stage/expanded/component.pkg/Payload" && find . -type f | sort)" = "./$PAYLOAD_DIR/timffle-socket-helper" ] || die "unexpected payload entries"
  [ "$(ls "$stage/expanded/component.pkg/Scripts")" = "postinstall" ] || die "unexpected scripts"
  if [ -f "$HELPER/../scripts/check-no-build-paths.py" ]; then
    python3 -I "$HELPER/../scripts/check-no-build-paths.py" "$stage/expanded" >/dev/null \
      || die "the expanded package carries this machine's home directory or user name"
  fi

  if [ "$PROFILE" != none ]; then
    echo "-- notarizing $name --"
    xcrun notarytool submit "$pkg" --keychain-profile "$PROFILE" --wait > "$stage/notary.log" 2>&1 || { cat "$stage/notary.log"; die "notarytool failed"; }
    grep -q 'status: Accepted' "$stage/notary.log" || { cat "$stage/notary.log"; die "notarization not accepted"; }
    xcrun stapler staple -q "$pkg" || die "stapling failed"
    spctl --assess --type install "$pkg" || die "Gatekeeper refuses $pkg"
  else
    echo "-- not notarized (TIMFFLE_NOTARY_PROFILE=none): test build, Gatekeeper will refuse it --"
  fi
done

(cd "$OUT" && shasum -a 256 timffle-helper-macos-arm64.pkg timffle-helper-macos-x64.pkg signed/darwin-arm64/timffle-socket-helper signed/darwin-amd64/timffle-socket-helper > SHA256SUMS.txt)
echo
echo "macOS helper packages: $OUT"
cat "$OUT/SHA256SUMS.txt"
[ "$PROFILE" != none ] && echo "Signed, notarized and stapled. Next: copy signed/darwin-*/timffle-socket-helper over the build's darwin-*/ and run package-installers.py with this directory."
exit 0
