#!/bin/sh
# Check the unpacked device app before either installer runs.
set -eu
app=${1:?Supply the path to the unpacked .app}

# Check the installed artifact, not just the source plist: an old generated
# project or an Xcode override must not silently lose the input declaration.
indirect=$(/usr/libexec/PlistBuddy -c 'Print :UIApplicationSupportsIndirectInputEvents' "$app/Info.plist" 2>/dev/null || true)
if [ "$indirect" != true ]; then
  echo "The built app does not enable native trackpad input (UIApplicationSupportsIndirectInputEvents)." >&2
  echo "Check that Xcode is using the Info.plist merged from src-tauri/Info.ios.plist, then rebuild." >&2
  exit 1
fi
echo "Trackpad input: native indirect input enabled in the built app."
scene_delegate=$(/usr/libexec/PlistBuddy -c 'Print :UIApplicationSceneManifest:UISceneConfigurations:UIWindowSceneSessionRoleApplication:0:UISceneDelegateClassName' "$app/Info.plist" 2>/dev/null || true)
multiple_scenes=$(/usr/libexec/PlistBuddy -c 'Print :UIApplicationSceneManifest:UIApplicationSupportsMultipleScenes' "$app/Info.plist" 2>/dev/null || true)
if [ "$scene_delegate" != TaoSceneDelegate ] || [ "$multiple_scenes" != false ]; then
  echo "The built app does not declare the expected single-window Tao scene. Check the merged Info.plist and rebuild." >&2
  exit 1
fi
echo "Window orientation: single-window Tao scene declared in the built app."

# What the app is actually signed with, and what its profile allows.
ents=$(codesign -d --entitlements - --xml "$app" 2>/dev/null || codesign -d --entitlements :- "$app" 2>/dev/null || true)
prof=$(security cms -D -i "$app/embedded.mobileprovision" 2>/dev/null || true)
key='<key>com.apple.developer.web-browser</key>'
if printf '%s' "$ents" | grep -q "$key"; then
  echo "Default browser: the app is signed with com.apple.developer.web-browser. After installing,"
  echo "choose Snorkle under Settings → Apps → Default Apps → Browser App."
elif printf '%s' "$prof" | grep -q "$key"; then
  echo "warning: the provisioning profile allows com.apple.developer.web-browser but the app was" >&2
  echo "         signed without it; iPadOS will not list Snorkle as a browser. Check" >&2
  echo "         src-tauri/gen/apple/*_iOS/*_iOS.entitlements (scripts/ios-entitlements.sh)." >&2
else
  echo "Default browser: not available in this build (no com.apple.developer.web-browser in the" >&2
  echo "signed app or its provisioning profile), so iPadOS will not list Snorkle under" >&2
  echo "Settings → Apps → Default Apps → Browser App. See README.md → Default browser." >&2
fi
