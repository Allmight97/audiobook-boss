#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
app="${1:?usage: bundle.sh <folder for ABB Blood.app>}/ABB Blood.app"
"${here}/../media/native/build.sh"
"${here}/../remote/bridge/build.sh"
rm -rf "${app}"
mkdir -p "${app}/Contents/MacOS" "${app}/Contents/Resources"
(cd "${here}/.." && blood pkg fetch && blood build abb.desktop.main --release -o "${app}/Contents/MacOS/abb-blood")
cp "${here}/Info.plist" "${app}/Contents/"
cp "${here}/../../crates/abb-app/icons/icon.icns" "${app}/Contents/Resources/"
codesign --force --sign - "${app}"
printf 'built %s\n' "${app}"
