#!/usr/bin/env bash
# 把构建出的裸二进制打成用户可直接解压/安装的发布包：
#   macOS  -> RavenChat-<version>-<platform>.zip（内含 RavenChat.app）
#   Linux  -> RavenChat-<version>-linux-x64.tar.gz（内含 RavenChat）
#   Windows-> RavenChat-<version>-windows-x64.zip（内含 RavenChat.exe）
#
# 用法：package-release.sh <version> <artifacts-dir> <out-dir> [icon.icns]
# artifacts-dir 布局为 <platform>/<binary>，与 actions/download-artifact 一致。
set -euo pipefail

version="${1:?usage: package-release.sh <version> <artifacts-dir> <out-dir> [icon.icns]}"
raw="${2:?}"
out="${3:?}"
icon="${4:-crates/raven-app/assets/icon.icns}"

mkdir -p "$out"
out="$(cd "$out" && pwd)"
raw="$(cd "$raw" && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

for platform in macos-arm64 macos-x64; do
  app="$tmp/RavenChat.app"
  rm -rf "$app"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  cp "$raw/$platform/RavenChat" "$app/Contents/MacOS/RavenChat"
  chmod 755 "$app/Contents/MacOS/RavenChat"
  cp "$icon" "$app/Contents/Resources/AppIcon.icns"
  printf 'APPL????' > "$app/Contents/PkgInfo"
  sed "s/@VERSION@/$version/g" > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>RavenChat</string>
  <key>CFBundleDisplayName</key>
  <string>RavenChat</string>
  <key>CFBundleExecutable</key>
  <string>RavenChat</string>
  <key>CFBundleIdentifier</key>
  <string>com.qingchuan.ravenchat</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>@VERSION@</string>
  <key>CFBundleVersion</key>
  <string>@VERSION@</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon.icns</string>
  <key>LSMinimumSystemVersion</key>
  <string>11.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
PLIST
  # 裸二进制自带 linker 的 ad-hoc 签名，塞进 .app 后需要重签整个 bundle，
  # 否则 codesign --verify 会报 "code has no resources but signature indicates they must be present"
  if command -v codesign >/dev/null 2>&1; then
    codesign --force --deep --sign - "$app"
  fi
  (cd "$tmp" && zip -q -r -y "$out/RavenChat-$version-$platform.zip" RavenChat.app)
  rm -rf "$app"
done

mkdir -p "$tmp/linux"
cp "$raw/linux-x64/RavenChat" "$tmp/linux/RavenChat"
chmod 755 "$tmp/linux/RavenChat"
tar -czf "$out/RavenChat-$version-linux-x64.tar.gz" -C "$tmp/linux" RavenChat

zip -q -j "$out/RavenChat-$version-windows-x64.zip" "$raw/windows-x64/RavenChat.exe"
