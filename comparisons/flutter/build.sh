#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
export FLUTTER_SUPPRESS_ANALYTICS=true CI=true
project="$PWD/target/sprint/flutter_run"
if [ ! -d "$project" ];then
  flutter --no-version-check create --no-pub --empty --platforms=macos --project-name canto_flutter_probe "$project"
fi
cp comparisons/flutter/main.dart "$project/lib/"
cd "$project"
cat >pubspec.yaml <<'YAML'
name: canto_flutter_probe
publish_to: none
environment:
  sdk: '>=3.6.0 <4.0.0'
dependencies:
  flutter:
    sdk: flutter
YAML
sed -i '' 's/MACOSX_DEPLOYMENT_TARGET = 10.14;/MACOSX_DEPLOYMENT_TARGET = 12.0;/g' macos/Runner.xcodeproj/project.pbxproj
flutter --no-version-check pub get --offline
flutter --no-version-check build macos --no-pub --release --config-only
xcodebuild -workspace macos/Runner.xcworkspace -scheme Runner -configuration Release \
  -derivedDataPath "$PWD/build/macos" -destination 'platform=macOS,arch=arm64' \
  ONLY_ACTIVE_ARCH=YES ARCHS=arm64 CODE_SIGN_IDENTITY=-
