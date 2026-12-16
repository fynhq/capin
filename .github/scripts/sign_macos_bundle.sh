#!/usr/bin/env bash
# Sign the bundle with the fixed self-signed certificate when CI imported one,
# otherwise fall back to an ad-hoc signature. The certificate keeps the
# code-signing identity stable so TCC grants survive updates; the identifier
# keeps the SMAppService login item stable in both modes.
set -euo pipefail

APP="${1:?usage: sign_macos_bundle.sh /path/to/Capin.app}"
IDENTIFIER="io.github.fynhq.capin"
SIGN_IDENTITY="${CAPIN_MACOS_SIGNING_IDENTITY:--}"

if [ ! -d "$APP/Contents/MacOS" ]; then
  echo "not a macOS app bundle: $APP" >&2
  exit 2
fi
if ! command -v codesign >/dev/null 2>&1; then
  echo "codesign is unavailable" >&2
  exit 2
fi

# Sign nested executables first, then the bundle. SMAppService records the
# code-signing identity, so this identifier must stay stable across builds.
while IFS= read -r -d '' binary; do
  codesign --force --sign "$SIGN_IDENTITY" "$binary"
done < <(find "$APP/Contents/MacOS" -type f -print0)

INFO_ID="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$APP/Contents/Info.plist")"
if [ "$INFO_ID" != "$IDENTIFIER" ]; then
  echo "Info.plist CFBundleIdentifier is '$INFO_ID', expected '$IDENTIFIER'" >&2
  exit 1
fi

codesign --force --sign "$SIGN_IDENTITY" --identifier "$IDENTIFIER" "$APP"
codesign --verify --deep --strict "$APP"

ACTUAL_ID="$(codesign -dv --verbose=4 "$APP" 2>&1 | sed -n 's/^Identifier=//p' | head -n 1)"
if [ "$ACTUAL_ID" != "$IDENTIFIER" ]; then
  echo "signed identifier is '$ACTUAL_ID', expected '$IDENTIFIER'" >&2
  exit 1
fi

if [ "$SIGN_IDENTITY" != "-" ]; then
  ACTUAL_AUTH="$(codesign -dv --verbose=4 "$APP" 2>&1 | sed -n 's/^Authority=//p' | head -n 1)"
  if [ "$ACTUAL_AUTH" != "$SIGN_IDENTITY" ]; then
    echo "signed authority is '$ACTUAL_AUTH', expected '$SIGN_IDENTITY'" >&2
    exit 1
  fi
  # TCC pins grants to the designated requirement; a cdhash-based requirement
  # would be invalidated by every rebuild.
  DESIGNATED="$(codesign -dr - "$APP" 2>&1)" || {
    echo "cannot read designated requirement: $DESIGNATED" >&2
    exit 1
  }
  case "$DESIGNATED" in
    *cdhash*)
      echo "designated requirement is cdhash-based, TCC grants will not survive updates: $DESIGNATED" >&2
      exit 1
      ;;
    *'certificate leaf = H"'*|*'certificate root = H"'*) ;;
    *)
      echo "designated requirement is not certificate-based: $DESIGNATED" >&2
      exit 1
      ;;
  esac
  echo "designated requirement: $DESIGNATED"
  echo "signed $APP with certificate identity $SIGN_IDENTITY ($IDENTIFIER)"
else
  echo "signed $APP with ad-hoc identity $IDENTIFIER"
fi
