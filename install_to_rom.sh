#!/usr/bin/env bash
# Evergreen (POCO M4 Pro 5G) Face Unlock HAL installer — installs ONLY into the vendor partition/root.
#
# Installs the standard-named HAL:
#   vendor/bin/hw/android.hardware.biometrics.face-service              (0755)
#   vendor/lib64/face/{libFaceDetectCA.so,libMegviiUnlock.so,libmegface.so,model_file,panorama_mgb}
#   vendor/etc/init/android.hardware.biometrics.face-service.rc         (0644)
#   vendor/etc/vintf/manifest/android.hardware.biometrics.face-service.xml (0644, AIDL v3)
#   vendor/etc/selinux/vendor_file_contexts   (+ binary + /data/vendor/face labels)
#   vendor/etc/selinux/vendor_sepolicy.cil    (+ evergreen_face_hal.cil)
#
# Usage:
#   ./install_to_rom.sh /path/to/unpacked_rom        # uses <rom>/vendor
#   ./install_to_rom.sh --vendor /path/to/vendor
#
# If a sibling config/ directory exists (DNA-style <vendor>/../config with
# vendor_fs_config and vendor_file_contexts), those per-file lists are updated too.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN="$SCRIPT_DIR/android.hardware.biometrics.face-service"
if [ ! -f "$BIN" ]; then
    BIN="$SCRIPT_DIR/target/aarch64-linux-android/release/evergreen-face-hal"
fi
LIB_FILES=(libmegface.so libMegviiUnlock.so libFaceDetectCA.so model_file panorama_mgb)
MARKER="; Evergreen Rust Face Unlock HAL (AIDL V3 service, standard android.hardware.biometrics.face-service)"
VENDOR=""
UPDATE_CONFIG=1
CLEAN_OLD=0

usage() {
    sed -n '2,19p' "$0" | sed 's/^# \{0,1\}//'
    cat <<'EOF'

Options:
  --vendor DIR         vendor root (the directory that contains bin/, etc/, lib64/, ...)
  --no-config-update   do not touch DNA-style sibling config/vendor_fs_config etc.
  --clean-old          delete legacy vendor/etc/face model dir + its config-list entries
  -h, --help           show this help
EOF
    exit "${1:-0}"
}

while [ $# -gt 0 ]; do
    case "$1" in
        --vendor) VENDOR="${2:-}"; shift 2 ;;
        --system-ext) echo "ERROR: --system-ext is no longer supported; this HAL is vendor-only." >&2; exit 1 ;;
        --no-config-update) UPDATE_CONFIG=0; shift ;;
        --clean-old) CLEAN_OLD=1; shift ;;
        -h|--help) usage 0 ;;
        -*) echo "Unknown option: $1" >&2; usage 1 ;;
        *)
            if [ -n "$VENDOR" ]; then echo "Unexpected argument: $1" >&2; usage 1; fi
            VENDOR="$1/vendor"
            shift
            ;;
    esac
done

if [ -z "$VENDOR" ]; then
    echo "ERROR: need --vendor DIR (or one unpacked ROM root)" >&2
    usage 1
fi
VENDOR="${VENDOR%/}"

[ -f "$BIN" ] || { echo "Binary not found: $BIN" >&2; echo "Build first: cd '$SCRIPT_DIR' && cargo build --release --target aarch64-linux-android" >&2; exit 1; }
[ -d "$VENDOR" ] || { echo "Vendor root not found: $VENDOR" >&2; exit 1; }
[ -w "$VENDOR" ] || { echo "ERROR: $VENDOR is not writable. On device run as root (su)." >&2; exit 1; }

echo "==> vendor: $VENDOR"

add_sorted_line() {
    local file="$1" line="$2"
    [ -f "$file" ] || return 0
    grep -Fqx -- "$line" "$file" && return 0
    printf '%s\n' "$line" >> "$file"
    LC_ALL=C sort -o "$file" "$file"
}

del_line_matching() {
    local file="$1" re="$2"
    [ -f "$file" ] || return 0
    grep -qE -- "$re" "$file" || return 0
    grep -vE -- "$re" "$file" > "$file.tmp.$$" && mv "$file.tmp.$$" "$file"
}

# ---------- 1. binary, Megvii libs/model, init rc, manifest ----------
echo "==> Installing standard HAL binary -> $VENDOR/bin/hw/android.hardware.biometrics.face-service"
install -Dm0755 "$BIN" "$VENDOR/bin/hw/android.hardware.biometrics.face-service"

LIB_DIR="$VENDOR/lib64/face"
echo "==> Installing Megvii libs/model -> $LIB_DIR/"
mkdir -p "$LIB_DIR"
rm -f "$LIB_DIR"/*
for f in "${LIB_FILES[@]}"; do
    install -Dm0644 "$SCRIPT_DIR/megvii_libs/$f" "$LIB_DIR/$f"
done
chmod 0755 "$LIB_DIR"

echo "==> Installing init rc -> $VENDOR/etc/init/android.hardware.biometrics.face-service.rc"
install -Dm0644 "$SCRIPT_DIR/rom_overlay/vendor/etc/init/android.hardware.biometrics.face-service.rc" \
    "$VENDOR/etc/init/android.hardware.biometrics.face-service.rc"

echo "==> Installing VINTF manifest (AIDL v3) -> $VENDOR/etc/vintf/manifest/android.hardware.biometrics.face-service.xml"
install -Dm0644 "$SCRIPT_DIR/rom_overlay/vendor/etc/vintf/manifest/android.hardware.biometrics.face-service.xml" \
    "$VENDOR/etc/vintf/manifest/android.hardware.biometrics.face-service.xml"

for old_rc in marble-face-hal.rc tapas-face-hal.rc evergreen-face-hal.rc; do
    if [ -f "$VENDOR/etc/init/$old_rc" ]; then
        echo "==> Removing old init rc: vendor/etc/init/$old_rc"
        rm -f "$VENDOR/etc/init/$old_rc"
    fi
done

if [ "$CLEAN_OLD" -eq 1 ] && [ -d "$VENDOR/etc/face" ]; then
    echo "==> Removing legacy vendor/etc/face model directory"
    rm -rf "$VENDOR/etc/face"
fi

# ---------- 2. SELinux: vendor_file_contexts + vendor_sepolicy.cil ----------
VFC="$VENDOR/etc/selinux/vendor_file_contexts"
if [ -f "$VFC" ]; then
    echo "==> Updating vendor_file_contexts (HAL binary + /data/vendor/face)"
    if ! grep -qE '^/vendor/bin/hw/android\\\.hardware\\\.biometrics\\\.face-service[[:space:]]' "$VFC"; then
        printf '/vendor/bin/hw/android\\.hardware\\.biometrics\\.face-service u:object_r:hal_face_default_exec:s0\n' >> "$VFC"
    fi
    if ! grep -qE '^/data/vendor/face\(/\.\*\)\?' "$VFC"; then
        printf '/data/vendor/face(/.*)?                                                          u:object_r:face_vendor_data_file:s0\n' >> "$VFC"
    fi
else
    echo "    [WARN] $VFC not found" >&2
fi

VCIL="$VENDOR/etc/selinux/vendor_sepolicy.cil"
if [ -f "$VCIL" ]; then
    echo "==> Updating vendor_sepolicy.cil"
    if ! grep -qF "$MARKER" "$VCIL"; then
        SUFFIX="_33_0"
        VERS_FILE="$VENDOR/etc/selinux/plat_sepolicy_vers.txt"
        if [ -f "$VERS_FILE" ]; then
            VER="$(tr -d ' \r\n' < "$VERS_FILE")"
            if printf '%s' "$VER" | grep -qE '^[0-9]+\.[0-9]+$'; then
                SUFFIX="_${VER/./_}"
            fi
        fi
        if [ "$SUFFIX" != "_33_0" ]; then
            echo "    using vendor sepolicy suffix $SUFFIX (from $VERS_FILE)"
        fi
        printf '\n' >> "$VCIL"
        sed "s/_33_0/${SUFFIX}/g" "$SCRIPT_DIR/rom_overlay/evergreen_face_hal.cil" >> "$VCIL"
    else
        echo "    (marker already present, not appending again)"
    fi
else
    echo "    [WARN] $VCIL not found" >&2
fi

# ---------- 3. DNA-style config lists ----------
if [ "$UPDATE_CONFIG" -eq 1 ]; then
    CFG_DIR="$VENDOR/../config"
    if [ -d "$CFG_DIR" ] && [ -f "$CFG_DIR/vendor_fs_config" ]; then
        echo "==> Updating vendor config lists in $(cd "$CFG_DIR" && pwd)"
        F="$CFG_DIR/vendor_fs_config"
        add_sorted_line "$F" "vendor/bin/hw/android.hardware.biometrics.face-service 0 2000 0755"
        add_sorted_line "$F" "vendor/etc/init/android.hardware.biometrics.face-service.rc 0 0 0644"
        add_sorted_line "$F" "vendor/etc/vintf/manifest/android.hardware.biometrics.face-service.xml 0 0 0644"
        add_sorted_line "$F" "vendor/lib64/face 0 0 0755"
        for f in "${LIB_FILES[@]}"; do
            add_sorted_line "$F" "vendor/lib64/face/$f 0 0 0644"
        done

        FC="$CFG_DIR/vendor_file_contexts"
        add_sorted_line "$FC" '/vendor/bin/hw/android\.hardware\.biometrics\.face-service u:object_r:hal_face_default_exec:s0'
        add_sorted_line "$FC" '/vendor/etc/init/android\.hardware\.biometrics\.face-service\.rc u:object_r:vendor_file:s0'
        add_sorted_line "$FC" '/vendor/etc/vintf/manifest/android\.hardware\.biometrics\.face-service\.xml u:object_r:vendor_file:s0'
        add_sorted_line "$FC" '/vendor/lib64/face u:object_r:vendor_file:s0'
        for f in "${LIB_FILES[@]}"; do
            esc="${f//./\\.}"
            add_sorted_line "$FC" "/vendor/lib64/face/$esc u:object_r:vendor_file:s0"
        done

        if [ "$CLEAN_OLD" -eq 1 ]; then
            del_line_matching "$F" '^vendor/etc/face(/| )'
            del_line_matching "$FC" '^/vendor/etc/face(/| )'
            del_line_matching "$FC" '^/vendor/etc/init/(marble|tapas|evergreen)-face-hal\.rc '
            del_line_matching "$F" '^vendor/etc/init/(marble|tapas|evergreen)-face-hal\.rc '
        fi
    fi
fi

echo
echo "==> Done."
echo "Installed into $VENDOR:"
echo "    bin/hw/android.hardware.biometrics.face-service"
echo "    lib64/face/*"
echo "    etc/init/android.hardware.biometrics.face-service.rc"
echo "    etc/vintf/manifest/android.hardware.biometrics.face-service.xml"
echo "    + vendor_file_contexts / vendor_sepolicy.cil updated"
echo
echo "After flashing: wipe old face data and re-enroll:"
echo "    adb shell su -c 'rm -rf /data/vendor_de/0/facedata /data/vendor/face'"
echo "Logs: adb logcat -s EvergreenFaceHal:*"
