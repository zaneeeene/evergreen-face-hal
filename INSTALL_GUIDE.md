# evergreen-face-hal — install guide

Face Unlock HAL for **POCO M4 Pro 5G / Redmi Note 11T 5G / Redmi Note 11S 5G**
(`evergreen` / `evergo` / `everpal`, MediaTek MT6833, Dimensity 810), installed
entirely in `/vendor` using the standard `android.hardware.biometrics.face-service`
names.

## What is inside

```
evergreen-face-hal/
  target/aarch64-linux-android/release/evergreen-face-hal   built HAL binary (ELF aarch64)
  megvii_libs/                                              Megvii Face++ libs + model
  rom_overlay/                                              vendor init rc, VINTF manifest (v3),
                                                            evergreen_face_hal.cil,
                                                            vendor_file_contexts.add
  src/ Cargo.toml Cargo.lock .cargo/ sysroot/               source, build config, stub libs
  install_to_rom.sh                                         vendor installer
```

The installed files are:

```
vendor/bin/hw/android.hardware.biometrics.face-service              (0755)
vendor/lib64/face/{libFaceDetectCA.so,libMegviiUnlock.so,libmegface.so,model_file,panorama_mgb}
vendor/etc/init/android.hardware.biometrics.face-service.rc         (0644)
vendor/etc/vintf/manifest/android.hardware.biometrics.face-service.xml (0644, AIDL v3)
vendor/etc/selinux/vendor_file_contexts   (+ binary + /data/vendor/face labels)
vendor/etc/selinux/vendor_sepolicy.cil    (+ evergreen_face_hal.cil)
```

## Option A — automatic install

```bash
bash install_to_rom.sh /path/to/unpacked_rom
# or
bash install_to_rom.sh --vendor /path/to/vendor_root
```

Run as root if the ROM tree is root-owned. The script:

1. installs `vendor/bin/hw/android.hardware.biometrics.face-service` (0755);
2. installs Megvii libs + model into `vendor/lib64/face/` (0644, dir 0755);
3. installs the init rc (service `vendor.face-default`, runs as `system`,
   `seclabel u:r:hal_face_default:s0`);
4. installs the VINTF manifest (AIDL v3);
5. removes stray `marble-face-hal.rc` / `tapas-face-hal.rc` / `evergreen-face-hal.rc`;
6. appends to `vendor/etc/selinux/vendor_file_contexts` if missing:
   ```
   /vendor/bin/hw/android\.hardware\.biometrics\.face-service u:object_r:hal_face_default_exec:s0
   /data/vendor/face(/.*)?                                    u:object_r:face_vendor_data_file:s0
   ```
7. appends `rom_overlay/evergreen_face_hal.cil` to
   `vendor/etc/selinux/vendor_sepolicy.cil` (idempotent via marker comment).
   It reads `vendor/etc/selinux/plat_sepolicy_vers.txt` and rewrites the `_33_0`
   type suffix to the ROM's actual version (e.g. `_32_0`, `_33_0`, `_35_0`);
8. if a sibling `config/` directory exists with `vendor_fs_config` /
   `vendor_file_contexts`, updates the per-file entries too.

Options: `--no-config-update` skips step 8; `--clean-old` also removes legacy
`vendor/etc/face` and old rc entries.

## Option B — manual merge

Copy the installed tree into your unpacked ROM's `vendor/` directory and append:
- both lines from `rom_overlay/vendor_file_contexts.add` to
  `vendor/etc/selinux/vendor_file_contexts`;
- `rom_overlay/evergreen_face_hal.cil` (with `_33_0` replaced by the suffix from
  `vendor/etc/selinux/plat_sepolicy_vers.txt`) to
  `vendor/etc/selinux/vendor_sepolicy.cil`.

Make sure permissions are right (binary 0755, libs/rc/manifest 0644) and update
your repacker's per-file fs_config / file_contexts lists if used.

## Evergreen-specific notes

- **CPU pinning:** `EVERGREEN_FACE_BIG_CORE` defaults to `6` (first Cortex-A76 on
  MT6833; `cpu0-5` are Cortex-A55).
- **Camera NDK:** the HAL dlopens `libcamera2ndk_vendor.so` from
  `/vendor/lib64` or `/odm/lib64` (and falls back to `/system/lib64/libcamera2ndk.so`
  if accessible). Set `EVERGREEN_CAMERA_NDK_LIB=/path/to/lib.so` to override.
  The stock evergreen vendor image must provide a vendor-compatible Camera2 NDK;
  otherwise the HAL logs the dlopen failure at startup.
- **Front camera:** OV16A1Q via MediaTek camera provider `@2.6`. Orientation and
  camera ID are detected at runtime from CameraCharacteristics.
- **SELinux:** the evergreen overlay is tuned against MTK vendor policy
  (`device/mediatek/sepolicy_vndr`) and does not reference Qualcomm-only types
  such as `vendor_hal_qspmhal_hwservice`. If your ROM's vendor policy version
  differs, let the installer rewrite the suffix; if it still fails, check
  `dmesg | grep avc` and adapt `evergreen_face_hal.cil`.
- **Framework:** implements AIDL V3 (`getInterfaceVersion = 3`, hash
  `fca1ab84dda6c013b251270d848eb6d964a6d765`) and declares version 3 in VINTF.
  The target is a modern ColorOS/Android framework (v3-v5 supported) with an
  Android 13-era MT6833 vendor.

## Repack, flash, clean old data

```bash
adb shell su -c 'rm -rf /data/vendor_de/0/facedata /data/vendor/face'
```

Reboot and enroll the face again in Settings.

## Verify

```bash
adb shell ps -AZ | grep android.hardware.biometrics.face-service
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

## Troubleshooting

- **SELinux denials:**
  ```bash
  adb shell su -c 'dmesg | grep -E "avc:.*(hal_face_default|face_service)"'
  ```
  Add the missing allow to `evergreen_face_hal.cil`, append once to
  `vendor_sepolicy.cil`, repack vendor.
- **Service not starting:** `adb logcat -b all -d | grep -E "vendor.face-default|evergreen_face|EvergreenFaceHal"`.
  If camera NDK dlopen fails, verify `libcamera2ndk_vendor.so` exists; if
  `libmediandk.so` fails, verify the ROM's LLNDK.
- **Enroll fails / no preview:** check `Opening front camera id=... orientation=...`
  in logs; the HAL retries without the preview surface and with the stock preview
  template if MTK camera rejects the tuned controls.
- **Face lost after reboot:** ensure `/data/vendor/face` is writable and labeled
  `face_vendor_data_file`; after enrollment it should contain `megvii_meta.bin`,
  `features.bin` and Megvii mock-TEE files.
- **Rebuild:** `cargo build --release --target aarch64-linux-android` from the
  `evergreen-face-hal` folder.
