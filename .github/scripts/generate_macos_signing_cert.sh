#!/usr/bin/env bash
# Generate the self-signed macOS code-signing certificate used for releases.
#
# Run once and keep using the same certificate. No Apple account, Developer
# Program membership or notarization is involved: this only makes the
# code-signing identity stable so the login item (SMAppService) and the TCC
# grants (screen recording, accessibility) survive updates.
#
# The certificate is RSA-2048/SHA-256 on purpose. macOS codesign accepts RSA
# and ECDSA certificates, but the PKI ecosystem is moving away from P-256 CA
# keys (browser trust changes start in March 2027), and Apple Developer ID
# certificates are RSA-2048. Post-quantum algorithms (ML-DSA) are not accepted
# by codesign and cannot be used for this identity yet.
#
# Outputs:
#   .github/macos-signing.pem          public certificate; commit it
#   <out>/macos-signing.p12           certificate + private key; never commit
#   <out>/macos-signing.password      password for the p12; never commit
#
# Replacing the certificate changes the signing identity: every user must
# approve screen recording access again. Back up the p12 and password.
set -euo pipefail

usage() {
  echo "usage: generate_macos_signing_cert.sh <secret-output-dir> [--force]" >&2
  echo "  <secret-output-dir> must be outside the repository" >&2
  exit 2
}

[ $# -ge 1 ] || usage
out="$1"
force=0
[ "${2:-}" = "--force" ] && force=1

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd -P)"
public_pem="$repo_root/.github/macos-signing.pem"
name="Capin Self-Signed"

if ! command -v openssl >/dev/null 2>&1; then
  echo "openssl is unavailable; install OpenSSL and retry" >&2
  exit 2
fi
if ! mkdir -p "$out"; then
  echo "cannot create output directory: $out" >&2
  exit 2
fi
out_abs="$(cd "$out" && pwd -P)"
case "$out_abs/" in
  "$repo_root"/*)
    echo "output directory must be outside the repository: $out_abs" >&2
    exit 2
    ;;
esac
if [ -f "$public_pem" ] && [ "$force" != 1 ]; then
  echo "refusing to replace an existing certificate: $public_pem" >&2
  echo "replacing it changes the signing identity and forces users to re-approve" >&2
  echo "screen recording access; pass --force only if rotation is intended" >&2
  exit 1
fi

umask 077
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

cat > "$work/cert.cnf" <<EOF
[req]
distinguished_name = dn
x509_extensions = ext
prompt = no
[dn]
CN = $name
O = Capin
[ext]
basicConstraints = critical, CA:false
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
subjectKeyIdentifier = hash
EOF

openssl req -x509 -newkey rsa:2048 -nodes -sha256 -days 7300 \
  -config "$work/cert.cnf" -keyout "$work/key.pem" -out "$work/cert.pem"

# Strip CR/LF: a carriage return from Windows OpenSSL would become part of the
# password and make the p12 unreadable in CI.
p12_pass="$(openssl rand -base64 24 | tr -d '\r\n')"
printf '%s' "$p12_pass" > "$work/macos-signing.password"
# macOS security import cannot read OpenSSL 3's default AES-encrypted p12;
# export with 3DES and a SHA-1 MAC instead. Pass the password through the
# environment: a "file:" path would not survive MSYS path translation on
# Windows when openssl is a native binary.
CAPIN_P12_PASS="$p12_pass" openssl pkcs12 -export -name "$name" \
  -inkey "$work/key.pem" -in "$work/cert.pem" \
  -keypbe PBE-SHA1-3DES -certpbe PBE-SHA1-3DES -macalg sha1 \
  -passout env:CAPIN_P12_PASS -out "$work/macos-signing.p12"

# Move everything into place only after all outputs were generated, so a
# failed run does not leave a certificate without its private key backup.
mv "$work/macos-signing.p12" "$out/macos-signing.p12"
mv "$work/macos-signing.password" "$out/macos-signing.password"
mv "$work/cert.pem" "$public_pem"
chmod 644 "$public_pem"

fingerprint="$(openssl x509 -in "$public_pem" -noout -fingerprint -sha256 \
  | sed 's/^[^=]*=//')"

echo "public certificate:  $public_pem"
echo "private bundle:      $out/macos-signing.p12"
echo "password:            $out/macos-signing.password"
echo "SHA-256 fingerprint: $fingerprint"
echo
echo "Next steps:"
echo "  1. Commit .github/macos-signing.pem."
echo "  2. Store the p12 as base64 (single line) in the repository secret"
echo "     MACOS_SIGNING_CERTIFICATE and the password in"
echo "     MACOS_SIGNING_CERTIFICATE_PASSWORD, either in the GitHub web UI or with:"
echo "       openssl base64 -A -in \"$out/macos-signing.p12\" | gh secret set MACOS_SIGNING_CERTIFICATE"
echo "       gh secret set MACOS_SIGNING_CERTIFICATE_PASSWORD < \"$out/macos-signing.password\""
echo "  3. Keep the p12 and password backed up outside the repository."
echo "     CI falls back to an ad-hoc signature until both secrets are configured."