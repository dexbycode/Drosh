#!/usr/bin/env bash
# Drosh fast pre-push checks — seconds, no Android SDK needed.
#
# Catches the errors that otherwise cost a Gradle/CI round trip: package/file
# layout, module import boundaries, JNI symbol parity, trailing whitespace /
# newline hygiene and shell-script syntax. It does NOT compile Kotlin — that
# still needs a Gradle build (SDK + the heavy test suite). Run from the repo
# root.
set -u

cd "$(dirname "$0")/.."
ROOT="$(pwd)"
FAIL=0

step() { printf '\n\033[1;36m== %s\033[0m\n' "$1"; }
ok()   { printf '\033[1;32m   ok\033[0m\n'; }

step "git diff --check (whitespace / newline)"
git diff --check && git diff --cached --check && ok || FAIL=1

step "Kotlin layout (package/file name rule)"
python3 tools/check-kotlin-layout.py && ok || FAIL=1

step "Module import boundaries"
( cd android && python3 ../tools/check-module-imports.py ) && ok || FAIL=1

step "JNI symbol parity"
python3 tools/check-jni-symbols.py && ok || FAIL=1

step "Shell scripts: bash -n"
fail=0
while IFS= read -r -d '' f; do
    if ! bash -n "$f"; then echo "   syntax error: $f"; fail=1; fi
done < <(find android/linux/src/main/assets -name '*.sh' -print0 2>/dev/null)
[ "$fail" -eq 0 ] && ok || FAIL=1

if [ "$FAIL" -eq 0 ]; then
    printf '\n\033[1;32mAll fast checks passed\033[0m\n'
else
    printf '\n\033[1;31mFast checks failed — fix before pushing\033[0m\n'
    exit 1
fi
