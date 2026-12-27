#!/usr/bin/env bash
set -euo pipefail

TARGET=aarch64-linux-android
OUT=android.hardware.biometrics.face-service

echo ">> cargo build --release --target ${TARGET}"
cargo build --release --target "${TARGET}"

SRC="target/${TARGET}/release/evergreen-face-hal"
cp -f "${SRC}" "./${OUT}"
chmod 0755 "./${OUT}"

echo ">> DONE: ./${OUT}"
ls -lh "./${OUT}" | awk '{print ">> Size: "$5}'
