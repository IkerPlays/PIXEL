#!/usr/bin/env bash
# Creates the permanent Android signing key, once. Keep the file and password safe
# and never commit them: losing them means users must uninstall before updating.
set -euo pipefail
file=${1:-pixel-release.jks}
[[ -e $file ]] && { echo "$file already exists" >&2; exit 1; }
read -rsp "New keystore password (6+ characters): " password; echo
keytool -genkeypair -keystore "$file" -storepass "$password" -keypass "$password" -alias pixel \
  -keyalg RSA -keysize 4096 -validity 10000 -dname "CN=Iker's Studio"
base64 < "$file" | tr -d '\n' > "$file.base64"
cat <<MSG

Add these secrets in GitHub: Settings > Secrets and variables > Actions
  ANDROID_KEYSTORE_BASE64    contents of $file.base64
  ANDROID_KEYSTORE_PASSWORD  the password you just typed
  ANDROID_KEY_ALIAS          pixel
Then delete $file.base64 and back up $file somewhere private.
MSG
