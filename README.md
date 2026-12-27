# evergreen-face-hal

Pure-Rust Android AIDL Face Unlock HAL (`android.hardware.biometrics.face.IFace/default`)
for the **POCO M4 Pro 5G / Redmi Note 11T 5G / Redmi Note 11S 5G**
(`evergreen` / `evergo` / `everpal`, MediaTek Dimensity 810 / MT6833).

This is a fork of [YumeTwinity/marble-face-hal](https://github.com/YumeTwinity/marble-face-hal)
adapted from [zaneeeene/tapas-face-hal](https://github.com/zaneeeene/tapas-face-hal)
(Redmi Note 12 4G / SM6225) to the MT6833 evergreen platform. It uses the
vendor-only `android.hardware.biometrics.face-service` layout and Megvii Face++
libs/model.

> See [CHANGELOG.md](CHANGELOG.md) for the full evergreen change list and credits.

## Installed layout

```
/vendor/bin/hw/android.hardware.biometrics.face-service
/vendor/etc/init/android.hardware.biometrics.face-service.rc   (service vendor.face-default)
/vendor/etc/vintf/manifest/android.hardware.biometrics.face-service.xml
/vendor/lib64/face/{libFaceDetectCA.so,libMegviiUnlock.so,libmegface.so,model_file,panorama_mgb}
/data/vendor/face/                                             (runtime templates)
```

Nothing goes in `system_ext`. The HAL runs as `system` in the standard
`hal_face_default` SELinux domain.

## Device adaptation

- **SoC / CPU pinning:** MT6833 has 6× Cortex-A55 (`cpu0-5`) and 2× Cortex-A76
  (`cpu6-7`). Megvii inference defaults to `cpu6` via `EVERGREEN_FACE_BIG_CORE=6`
  (override with the env var if your governor/topology differs).
- **Camera:** foreground camera is the 16 MP OV16A1Q on the MediaTek camera
  provider (`android.hardware.camera.provider@2.6`). The HAL auto-selects the
  front camera and reads `SENSOR_ORIENTATION` dynamically. Camera2 is loaded
  from `libcamera2ndk_vendor.so` (or `EVERGREEN_CAMERA_NDK_LIB` override) plus
  LLNDK `libmediandk.so`; if the vendor image does not ship
  `libcamera2ndk_vendor.so`, the HAL logs the dlopen failure and cannot open the
  camera.
- **AIDL V3:** implements `getInterfaceVersion() = 3` (hash
  `fca1ab84dda6c013b251270d848eb6d964a6d765`) and declares version 3 in the
  VINTF manifest for ColorOS/modern frameworks while remaining compatible with
  the vendor Camera2 NDK `NativeHandle` preview path.
- **SELinux:** `rom_overlay/evergreen_face_hal.cil` is written for vendor
  sepolicy suffix `_31_0`; `install_to_rom.sh` rewrites `_31_0` automatically
  from `vendor/etc/selinux/plat_sepolicy_vers.txt`. It avoids Qualcomm-only
  service types (no `vendor_hal_qspmhal_hwservice`) so it links on MTK vendor policy.
- **Templates:** stored in `/data/vendor/face` (`megvii_meta.bin`, `features.bin`)
  under the platform `face_vendor_data_file` label with Megvii mock-TEE files.

## Build (Termux on-device works)

```bash
pkg install rust
./build.sh
# -> ./android.hardware.biometrics.face-service
```

(Or run `cargo build --release --target aarch64-linux-android` directly; the raw
Cargo binary is `target/aarch64-linux-android/release/evergreen-face-hal`.)


## Install

```bash
./install_to_rom.sh /path/to/unpacked_rom          # uses <rom>/vendor
# or
./install_to_rom.sh --vendor /path/to/vendor_root
```

See [INSTALL_GUIDE.md](INSTALL_GUIDE.md) for automatic/manual install, SELinux
suffix handling, vendor config lists and troubleshooting.

## Verify on device

```bash
adb shell ps -AZ | grep android.hardware.biometrics.face-service
# expect u:r:hal_face_default:s0 ... android.hardware.biometrics.face-service
adb shell service check android.hardware.biometrics.face.IFace/default
adb shell dumpsys face
adb logcat -s EvergreenFaceHal:*
```

Expected startup logs:

```
EvergreenFaceHal: Starting Evergreen (POCO M4 Pro 5G / MT6833) Rust Face Unlock HAL (AIDL V3, standard android.hardware.biometrics.face-service)...
EvergreenFaceHal: Loading Megvii Face++ Engine from /vendor/lib64/face...
EvergreenFaceHal: Megvii Face++ engine ready (detect_area rc=0, stored_features=0)
EvergreenFaceHal: Registered AIDL service: android.hardware.biometrics.face.IFace/default
EvergreenFaceHal: Evergreen Face HAL running and ready.
```

## Credits

- **[YumeTwinity/marble-face-hal](https://github.com/YumeTwinity/marble-face-hal)** —
  original Rust AIDL Face Unlock HAL, Camera2 NDK pipeline, Megvii vtable,
  auth/enroll state machine and SELinux policy.
- **[zaneeeene/tapas-face-hal](https://github.com/zaneeeene/tapas-face-hal)** —
  vendor-only standard-named AIDL V3 port, MTK/Qualcomm vendor Camera2
  NDK loading, preview NativeHandle enrollment and `hal_face_default` CIL overlay
  that this evergreen port is derived from.
- **Megvii Face++** libs/model (`libmegface.so`, `libMegviiUnlock.so`,
  `libFaceDetectCA.so`, `model_file`, `panorama_mgb`) — Motorola / Megvii.
