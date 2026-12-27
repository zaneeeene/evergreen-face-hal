# Changelog — evergreen-face-hal

## Credits

- **Original upstream:** [YumeTwinity/marble-face-hal](https://github.com/YumeTwinity/marble-face-hal)
  by **YumeTwinity** — Rust AIDL Face Unlock HAL, Camera2 NDK pipeline, Megvii
  vtable, auth/enroll state machine and SELinux policy.
- **Base port:** [zaneeeene/tapas-face-hal](https://github.com/zaneeeene/tapas-face-hal)
  by **zaneeeene** — vendor-only standard-named `android.hardware.biometrics.face-service`
  port, AIDL V3 with `NativeHandle` preview enrollment, vendor Camera2 NDK
  dynamic loading, `hal_face_default` CIL overlay and installer framework.
- **Megvii Face++ libraries/model:** Motorola / Megvii (`libmegface.so`,
  `libMegviiUnlock.so`, `libFaceDetectCA.so`, `model_file`, `panorama_mgb`).
- **Device references:** [Xiaomi-MT6833/kernel_xiaomi_evergo](https://github.com/Xiaomi-MT6833/kernel_xiaomi_evergo)
  and [Xiaomi-MT6833/device_xiaomi_everpal](https://github.com/Xiaomi-MT6833/device_xiaomi_everpal).

## Evergreen (POCO M4 Pro 5G / MT6833) changes from tapas-face-hal

- Crate renamed to `evergreen-face-hal`; binary output is
  `target/aarch64-linux-android/release/evergreen-face-hal`.
- Log tag changed to `EvergreenFaceHal`; startup log identifies the
  POCO M4 Pro 5G / MT6833 target.
- Default Megvii big-core pin changed from `4` (Snapdragon 685 Cortex-A73) to
  `6` (first MT6833 Cortex-A76; `cpu0-5` are Cortex-A55). New env vars
  `EVERGREEN_FACE_BIG_CORE`, `EVERGREEN_FACE_LIB_DIR`,
  `EVERGREEN_FACE_STORE_DIR`; legacy `TAPAS_FACE_*` names are still accepted.
- Init rc sets `EVERGREEN_FACE_*` and `EVERGREEN_FACE_BIG_CORE=6`.
- Camera2 NDK loader gained `/vendor/lib64/hw` and `/odm/lib64/hw` fallbacks,
  a `/system/lib64/libcamera2ndk.so` fallback, and the
  `EVERGREEN_CAMERA_NDK_LIB` override for MediaTek vendor images.
- SELinux CIL renamed to `rom_overlay/evergreen_face_hal.cil`; removed the
  Qualcomm-only `vendor_hal_qspmhal_hwservice` rule so it links against MTK
  vendor policy (`device/mediatek/sepolicy_vndr`).
- SELinux CIL defaults to the evergreen vendor sepolicy suffix `_31_0`
  (vndk 31 / Android 12 vendor). `install_to_rom.sh` reads
  `vendor/etc/selinux/plat_sepolicy_vers.txt` and rewrites `_31_0` if the ROM
  reports a different version; it also handles the renamed binary/rc/CIL files.
- README and INSTALL_GUIDE rewritten for evergreen/MT6833 (OV16A1Q front camera,
  MediaTek camera provider `@2.6`, MT6833 CPU topology); full credits retained
  in both files.
- Added `build.sh` to emit the correctly named HAL binary `android.hardware.biometrics.face-service`; `install_to_rom.sh` prefers that file.
- Removed leftover marble-face-hal system_ext overlay, manifest and unused
  `libcamera2ndk.so` / `libmediandk.so` / `libnativewindow.so` stubs.
- Build-tested with `cargo build --release --target aarch64-linux-android`;
  on-device camera/SELinux testing on evergreen is still required.
