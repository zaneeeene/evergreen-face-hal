#![allow(non_camel_case_types, dead_code)]

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

use crate::{log_e, log_i, log_w};

pub type camera_status_t = i32;
pub type media_status_t = i32;

const ACAMERA_OK: camera_status_t = 0;
const AMEDIA_OK: media_status_t = 0;
const AIMAGE_FORMAT_YUV_420_888: i32 = 0x23;
const TEMPLATE_PREVIEW: i32 = 1;
const RTLD_NOW: c_int = 2;

// Android Camera Metadata tag IDs
const ACAMERA_LENS_FACING: u32 = 524293; // 0x80005
const ACAMERA_SENSOR_ORIENTATION: u32 = 917506; // 0xE0002
const ACAMERA_CONTROL_AE_TARGET_FPS_RANGE: u32 = 0x00010007;
const ACAMERA_CONTROL_AF_MODE: u32 = 0x0001000A;
const ACAMERA_NOISE_REDUCTION_MODE: u32 = 0x000A0000;
const ACAMERA_LENS_FACING_FRONT: u8 = 0;

extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
    fn close(fd: c_int) -> c_int;
}

pub enum ACameraManager {}
pub enum ACameraDevice {}
pub enum ACameraMetadata {}
pub enum ACameraCaptureSession {}
pub enum ACaptureSessionOutputContainer {}
pub enum ACaptureSessionOutput {}
pub enum ACameraOutputTarget {}
pub enum ACaptureRequest {}
pub enum AImageReader {}
pub enum AImage {}

pub struct NativeHandleBuf {
    raw: Vec<i32>,
    fds: Vec<c_int>,
}

unsafe impl Send for NativeHandleBuf {}

impl NativeHandleBuf {
    pub fn new(raw: Vec<i32>, fds: Vec<c_int>) -> Self {
        Self { raw, fds }
    }

    pub fn as_ptr(&self) -> *const c_void {
        self.raw.as_ptr() as *const c_void
    }
}

impl Drop for NativeHandleBuf {
    fn drop(&mut self) {
        for &fd in &self.fds {
            if fd >= 0 {
                unsafe {
                    close(fd);
                }
            }
        }
    }
}

#[repr(C)]
pub struct ACameraIdList {
    pub num_cameras: c_int,
    pub camera_ids: *mut *const c_char,
}

#[repr(C)]
pub union ACameraMetadata_const_entry_data {
    pub u8_ptr: *const u8,
    pub i32_ptr: *const i32,
    pub f_ptr: *const f32,
    pub i64_ptr: *const i64,
    pub d_ptr: *const f64,
}

#[repr(C)]
pub struct ACameraMetadata_const_entry {
    pub tag: u32,
    pub data_type: u8,
    pub count: u32,
    pub data: ACameraMetadata_const_entry_data,
}

#[repr(C)]
pub struct ACameraDevice_StateCallbacks {
    pub context: *mut c_void,
    pub on_disconnected: Option<unsafe extern "C" fn(*mut c_void, *mut ACameraDevice)>,
    pub on_error: Option<unsafe extern "C" fn(*mut c_void, *mut ACameraDevice, c_int)>,
}

#[repr(C)]
pub struct ACameraCaptureSession_stateCallbacks {
    pub context: *mut c_void,
    pub on_closed: Option<unsafe extern "C" fn(*mut c_void, *mut ACameraCaptureSession)>,
    pub on_ready: Option<unsafe extern "C" fn(*mut c_void, *mut ACameraCaptureSession)>,
    pub on_active: Option<unsafe extern "C" fn(*mut c_void, *mut ACameraCaptureSession)>,
}

#[repr(C)]
pub struct AImageReader_ImageListener {
    pub context: *mut c_void,
    pub on_image_available: Option<unsafe extern "C" fn(*mut c_void, *mut AImageReader)>,
}

/// Camera2 NDK loaded dynamically from the **vendor** variant
/// (`libcamera2ndk_vendor.so`, shipped by Android 13+ vendor images including MT6833)
/// plus the LLNDK `libmediandk.so`. This lets the HAL live in /vendor.
/// `EVERGREEN_CAMERA_NDK_LIB` can override the camera NDK path for debugging.
struct CamApi {
    mgr_create: unsafe extern "C" fn() -> *mut ACameraManager,
    mgr_delete: unsafe extern "C" fn(*mut ACameraManager),
    mgr_get_ids: unsafe extern "C" fn(*mut ACameraManager, *mut *mut ACameraIdList) -> camera_status_t,
    mgr_del_ids: unsafe extern "C" fn(*mut ACameraIdList),
    mgr_get_chars: unsafe extern "C" fn(
        *mut ACameraManager,
        *const c_char,
        *mut *mut ACameraMetadata,
    ) -> camera_status_t,
    meta_get_entry: unsafe extern "C" fn(
        *const ACameraMetadata,
        u32,
        *mut ACameraMetadata_const_entry,
    ) -> camera_status_t,
    meta_free: unsafe extern "C" fn(*mut ACameraMetadata),
    mgr_open: unsafe extern "C" fn(
        *mut ACameraManager,
        *const c_char,
        *mut ACameraDevice_StateCallbacks,
        *mut *mut ACameraDevice,
    ) -> camera_status_t,
    dev_close: unsafe extern "C" fn(*mut ACameraDevice) -> camera_status_t,
    dev_create_req: unsafe extern "C" fn(
        *const ACameraDevice,
        c_int,
        *mut *mut ACaptureRequest,
    ) -> camera_status_t,
    req_free: unsafe extern "C" fn(*mut ACaptureRequest),
    target_create: unsafe extern "C" fn(*const c_void, *mut *mut ACameraOutputTarget) -> camera_status_t,
    target_free: unsafe extern "C" fn(*mut ACameraOutputTarget),
    req_add_target: unsafe extern "C" fn(*mut ACaptureRequest, *const ACameraOutputTarget) -> camera_status_t,
    req_set_u8: unsafe extern "C" fn(*mut ACaptureRequest, u32, u32, *const u8) -> camera_status_t,
    req_set_i32: unsafe extern "C" fn(*mut ACaptureRequest, u32, u32, *const i32) -> camera_status_t,
    cont_create: unsafe extern "C" fn(*mut *mut ACaptureSessionOutputContainer) -> camera_status_t,
    cont_free: unsafe extern "C" fn(*mut ACaptureSessionOutputContainer),
    out_create: unsafe extern "C" fn(*const c_void, *mut *mut ACaptureSessionOutput) -> camera_status_t,
    out_free: unsafe extern "C" fn(*mut ACaptureSessionOutput),
    cont_add: unsafe extern "C" fn(
        *mut ACaptureSessionOutputContainer,
        *const ACaptureSessionOutput,
    ) -> camera_status_t,
    dev_create_sess: unsafe extern "C" fn(
        *mut ACameraDevice,
        *const ACaptureSessionOutputContainer,
        *const ACameraCaptureSession_stateCallbacks,
        *mut *mut ACameraCaptureSession,
    ) -> camera_status_t,
    sess_repeat: unsafe extern "C" fn(
        *mut ACameraCaptureSession,
        *mut c_void,
        c_int,
        *mut *mut ACaptureRequest,
        *mut c_int,
    ) -> camera_status_t,
    sess_stop: unsafe extern "C" fn(*mut ACameraCaptureSession) -> camera_status_t,
    sess_close: unsafe extern "C" fn(*mut ACameraCaptureSession),

    ir_new: unsafe extern "C" fn(i32, i32, i32, i32, *mut *mut AImageReader) -> media_status_t,
    ir_delete: unsafe extern "C" fn(*mut AImageReader),
    ir_get_nh: unsafe extern "C" fn(*mut AImageReader, *mut *mut c_void) -> media_status_t,
    ir_set_listener: unsafe extern "C" fn(
        *mut AImageReader,
        *mut AImageReader_ImageListener,
    ) -> media_status_t,
    ir_acquire: unsafe extern "C" fn(*mut AImageReader, *mut *mut AImage) -> media_status_t,
    img_delete: unsafe extern "C" fn(*mut AImage),
    img_width: unsafe extern "C" fn(*const AImage, *mut i32) -> media_status_t,
    img_height: unsafe extern "C" fn(*const AImage, *mut i32) -> media_status_t,
    img_plane_data: unsafe extern "C" fn(
        *const AImage,
        c_int,
        *mut *mut u8,
        *mut c_int,
    ) -> media_status_t,
    img_plane_rstride: unsafe extern "C" fn(*const AImage, c_int, *mut i32) -> media_status_t,
    img_plane_pstride: unsafe extern "C" fn(*const AImage, c_int, *mut i32) -> media_status_t,
}

unsafe impl Send for CamApi {}
unsafe impl Sync for CamApi {}

static CAM_API: OnceLock<Option<CamApi>> = OnceLock::new();

fn dlerr_str() -> String {
    unsafe {
        let e = dlerror();
        if e.is_null() {
            "unknown dlopen error".to_string()
        } else {
            CStr::from_ptr(e).to_string_lossy().into_owned()
        }
    }
}

fn cam_api() -> Option<&'static CamApi> {
    CAM_API
        .get_or_init(|| unsafe {
            let open_any = |name: &str, paths: &[&str]| -> *mut c_void {
                let mut last = String::new();
                for p in paths {
                    let cs = CString::new(*p).unwrap();
                    let h = dlopen(cs.as_ptr(), RTLD_NOW);
                    if !h.is_null() {
                        return h;
                    }
                    last = dlerr_str();
                }
                let cs = CString::new(name).unwrap();
                let h = dlopen(cs.as_ptr(), RTLD_NOW);
                if h.is_null() {
                    log_w!("dlopen({}) failed: {} ({})", name, dlerr_str(), last);
                }
                h
            };
            let cam = if let Ok(custom) = std::env::var("EVERGREEN_CAMERA_NDK_LIB") {
                let cs = CString::new(custom.as_str()).unwrap();
                let h = dlopen(cs.as_ptr(), RTLD_NOW);
                if h.is_null() {
                    log_w!("dlopen({}) failed: {}", custom, dlerr_str());
                }
                h
            } else {
                open_any(
                    "libcamera2ndk_vendor.so",
                    &[
                        "/vendor/lib64/libcamera2ndk_vendor.so",
                        "/odm/lib64/libcamera2ndk_vendor.so",
                        "/vendor/lib64/hw/libcamera2ndk_vendor.so",
                        "/odm/lib64/hw/libcamera2ndk_vendor.so",
                        "/system/lib64/libcamera2ndk.so",
                    ],
                )
            };
            let med = open_any(
                "libmediandk.so",
                &["/system/lib64/libmediandk.so", "/system_ext/lib64/libmediandk.so"],
            );
            if cam.is_null() || med.is_null() {
                log_w!("Failed to dlopen libcamera2ndk_vendor.so / libmediandk.so");
                return None;
            }
            macro_rules! load {
                ($lib:expr, $name:expr) => {{
                    let cs = CString::new($name).unwrap();
                    let p = dlsym($lib, cs.as_ptr());
                    if p.is_null() {
                        log_w!("Missing symbol: {}", $name);
                        return None;
                    }
                    std::mem::transmute_copy(&p)
                }};
            }
            Some(CamApi {
                mgr_create: load!(cam, "ACameraManager_create"),
                mgr_delete: load!(cam, "ACameraManager_delete"),
                mgr_get_ids: load!(cam, "ACameraManager_getCameraIdList"),
                mgr_del_ids: load!(cam, "ACameraManager_deleteCameraIdList"),
                mgr_get_chars: load!(cam, "ACameraManager_getCameraCharacteristics"),
                meta_get_entry: load!(cam, "ACameraMetadata_getConstEntry"),
                meta_free: load!(cam, "ACameraMetadata_free"),
                mgr_open: load!(cam, "ACameraManager_openCamera"),
                dev_close: load!(cam, "ACameraDevice_close"),
                dev_create_req: load!(cam, "ACameraDevice_createCaptureRequest"),
                req_free: load!(cam, "ACaptureRequest_free"),
                target_create: load!(cam, "ACameraOutputTarget_create"),
                target_free: load!(cam, "ACameraOutputTarget_free"),
                req_add_target: load!(cam, "ACaptureRequest_addTarget"),
                req_set_u8: load!(cam, "ACaptureRequest_setEntry_u8"),
                req_set_i32: load!(cam, "ACaptureRequest_setEntry_i32"),
                cont_create: load!(cam, "ACaptureSessionOutputContainer_create"),
                cont_free: load!(cam, "ACaptureSessionOutputContainer_free"),
                out_create: load!(cam, "ACaptureSessionOutput_create"),
                out_free: load!(cam, "ACaptureSessionOutput_free"),
                cont_add: load!(cam, "ACaptureSessionOutputContainer_add"),
                dev_create_sess: load!(cam, "ACameraDevice_createCaptureSession"),
                sess_repeat: load!(cam, "ACameraCaptureSession_setRepeatingRequest"),
                sess_stop: load!(cam, "ACameraCaptureSession_stopRepeating"),
                sess_close: load!(cam, "ACameraCaptureSession_close"),
                ir_new: load!(med, "AImageReader_new"),
                ir_delete: load!(med, "AImageReader_delete"),
                ir_get_nh: load!(med, "AImageReader_getWindowNativeHandle"),
                ir_set_listener: load!(med, "AImageReader_setImageListener"),
                ir_acquire: load!(med, "AImageReader_acquireLatestImage"),
                img_delete: load!(med, "AImage_delete"),
                img_width: load!(med, "AImage_getWidth"),
                img_height: load!(med, "AImage_getHeight"),
                img_plane_data: load!(med, "AImage_getPlaneData"),
                img_plane_rstride: load!(med, "AImage_getPlaneRowStride"),
                img_plane_pstride: load!(med, "AImage_getPlanePixelStride"),
            })
        })
        .as_ref()
}

static CACHED_FRONT_CAM: OnceLock<(String, i32)> = OnceLock::new();

pub struct Nv21Frame {
    pub width: usize,
    pub height: usize,
    pub angle: i32,
    pub data: Vec<u8>, // NV21 (Y plane + interleaved VU plane)
}

struct FrameSlot {
    orientation: i32,
    latest: Mutex<(u64, Option<Nv21Frame>)>,
    cvar: Condvar,
}

unsafe extern "C" fn on_camera_disconnected(_ctx: *mut c_void, _dev: *mut ACameraDevice) {
    log_w!("Front camera disconnected");
}

unsafe extern "C" fn on_camera_error(_ctx: *mut c_void, _dev: *mut ACameraDevice, err: c_int) {
    log_e!("Front camera error: {}", err);
}

unsafe extern "C" fn on_image_available(ctx: *mut c_void, reader: *mut AImageReader) {
    if ctx.is_null() || reader.is_null() {
        return;
    }
    let Some(api) = cam_api() else { return };
    let slot = &*(ctx as *const FrameSlot);
    let mut img: *mut AImage = ptr::null_mut();
    if (api.ir_acquire)(reader, &mut img) != AMEDIA_OK || img.is_null() {
        return;
    }

    // Skip YUV->NV21 conversion if the worker hasn't consumed the previous frame yet.
    {
        let guard = slot.latest.lock().unwrap();
        if guard.1.is_some() {
            (api.img_delete)(img);
            return;
        }
    }

    let frame = yuv420_to_nv21(api, img, slot.orientation);
    (api.img_delete)(img);

    if let Some(nv21) = frame {
        let mut guard = slot.latest.lock().unwrap();
        guard.0 += 1;
        guard.1 = Some(nv21);
        slot.cvar.notify_all();
    }
}

unsafe fn yuv420_to_nv21(api: &CamApi, img: *const AImage, orientation: i32) -> Option<Nv21Frame> {
    let mut w = 0i32;
    let mut h = 0i32;
    if (api.img_width)(img, &mut w) != AMEDIA_OK || (api.img_height)(img, &mut h) != AMEDIA_OK {
        return None;
    }
    let (w, h) = (w as usize, h as usize);
    if w == 0 || h == 0 || (w & 1) != 0 || (h & 1) != 0 {
        return None;
    }

    let mut y_ptr = ptr::null_mut();
    let mut u_ptr = ptr::null_mut();
    let mut v_ptr = ptr::null_mut();
    let mut y_len = 0;
    let mut u_len = 0;
    let mut v_len = 0;
    let mut y_row = 0;
    let mut u_row = 0;
    let mut v_row = 0;
    let mut u_pix = 0;
    let mut v_pix = 0;

    if (api.img_plane_data)(img, 0, &mut y_ptr, &mut y_len) != AMEDIA_OK
        || (api.img_plane_data)(img, 1, &mut u_ptr, &mut u_len) != AMEDIA_OK
        || (api.img_plane_data)(img, 2, &mut v_ptr, &mut v_len) != AMEDIA_OK
    {
        return None;
    }
    (api.img_plane_rstride)(img, 0, &mut y_row);
    (api.img_plane_rstride)(img, 1, &mut u_row);
    (api.img_plane_rstride)(img, 2, &mut v_row);
    (api.img_plane_pstride)(img, 1, &mut u_pix);
    (api.img_plane_pstride)(img, 2, &mut v_pix);

    let (y_row, u_row, v_row) = (y_row as usize, u_row as usize, v_row as usize);
    let (u_pix, v_pix) = (u_pix as usize, v_pix as usize);
    let (y_len, u_len, v_len) = (y_len as usize, u_len as usize, v_len as usize);

    let uv_h = h / 2;
    let uv_w = w / 2;
    let max_y = (h - 1) * y_row + (w - 1);
    let max_u = (uv_h - 1) * u_row + (uv_w - 1) * u_pix;
    let max_v = (uv_h - 1) * v_row + (uv_w - 1) * v_pix;
    if max_y >= y_len || max_u >= u_len || max_v >= v_len {
        return None;
    }

    let y_size = w * h;
    let mut out = vec![0u8; y_size + y_size / 2];
    let dst_ptr = out.as_mut_ptr();

    // 1. Copy Y plane (single memcpy when tightly packed)
    if y_row == w {
        ptr::copy_nonoverlapping(y_ptr, dst_ptr, y_size);
    } else {
        for r in 0..h {
            ptr::copy_nonoverlapping(y_ptr.add(r * y_row), dst_ptr.add(r * w), w);
        }
    }

    // 2. Copy interleaved VU plane (NV21)
    let vu_dst = dst_ptr.add(y_size);
    let is_native_nv21 = v_pix == 2
        && u_pix == 2
        && v_row == u_row
        && (v_ptr as usize).wrapping_add(1) == (u_ptr as usize);

    if is_native_nv21 {
        for r in 0..uv_h {
            let src_off = r * v_row;
            if src_off + w <= v_len {
                ptr::copy_nonoverlapping(v_ptr.add(src_off), vu_dst.add(r * w), w);
            } else {
                ptr::copy_nonoverlapping(v_ptr.add(src_off), vu_dst.add(r * w), w - 1);
                *vu_dst.add(r * w + w - 1) = *u_ptr.add(src_off + w - 2);
            }
        }
    } else {
        for r in 0..uv_h {
            let v_base = r * v_row;
            let u_base = r * u_row;
            let d_base = r * w;
            for c in 0..uv_w {
                *vu_dst.add(d_base + c * 2) = *v_ptr.add(v_base + c * v_pix);
                *vu_dst.add(d_base + c * 2 + 1) = *u_ptr.add(u_base + c * u_pix);
            }
        }
    }

    Some(Nv21Frame {
        width: w,
        height: h,
        angle: orientation,
        data: out,
    })
}

pub struct FrontCamera {
    manager: *mut ACameraManager,
    device: *mut ACameraDevice,
    session: *mut ACameraCaptureSession,
    request: *mut ACaptureRequest,
    target: *mut ACameraOutputTarget,
    preview_target: *mut ACameraOutputTarget,
    output: *mut ACaptureSessionOutput,
    preview_output: *mut ACaptureSessionOutput,
    container: *mut ACaptureSessionOutputContainer,
    reader: *mut AImageReader,
    slot: Arc<FrameSlot>,
    _preview_nh: Option<NativeHandleBuf>,
    _listener: Box<AImageReader_ImageListener>,
    _dev_cb: Box<ACameraDevice_StateCallbacks>,
    _sess_cb: Box<ACameraCaptureSession_stateCallbacks>,
}

impl FrontCamera {
    /// `preview_nh` is the framework's enroll preview native handle (from AIDL V3 `enroll` /
    /// `enrollWithContext`), attached to the vendor Camera2 session as a second target.
    pub fn open(preview_nh: Option<NativeHandleBuf>) -> Result<Self, String> {
        let t_open = std::time::Instant::now();
        unsafe {
            let api = cam_api().ok_or_else(|| "vendor camera NDK unavailable".to_string())?;
            let manager = (api.mgr_create)();
            if manager.is_null() {
                return Err("ACameraManager_create failed".into());
            }

            // ---- select front camera + orientation ----
            let (cam_id, orientation) = if let Some(cached) = CACHED_FRONT_CAM.get() {
                cached.clone()
            } else {
                let mut id_list: *mut ACameraIdList = ptr::null_mut();
                if (api.mgr_get_ids)(manager, &mut id_list) != ACAMERA_OK || id_list.is_null() {
                    (api.mgr_delete)(manager);
                    return Err("ACameraManager_getCameraIdList failed".into());
                }
                let mut front_id: Option<String> = None;
                let mut orient: i32 = 270;
                let n = (*id_list).num_cameras;
                for i in 0..n {
                    let cid_ptr = *(*id_list).camera_ids.offset(i as isize);
                    let mut meta: *mut ACameraMetadata = ptr::null_mut();
                    if (api.mgr_get_chars)(manager, cid_ptr, &mut meta) == ACAMERA_OK
                        && !meta.is_null()
                    {
                        let mut entry: ACameraMetadata_const_entry = std::mem::zeroed();
                        if (api.meta_get_entry)(meta, ACAMERA_LENS_FACING, &mut entry) == ACAMERA_OK
                            && entry.count > 0
                            && !entry.data.u8_ptr.is_null()
                        {
                            let facing = *entry.data.u8_ptr;
                            if facing == ACAMERA_LENS_FACING_FRONT {
                                front_id =
                                    Some(CStr::from_ptr(cid_ptr).to_string_lossy().into_owned());
                                let mut oentry: ACameraMetadata_const_entry = std::mem::zeroed();
                                if (api.meta_get_entry)(
                                    meta,
                                    ACAMERA_SENSOR_ORIENTATION,
                                    &mut oentry,
                                ) == ACAMERA_OK
                                    && oentry.count > 0
                                    && !oentry.data.i32_ptr.is_null()
                                {
                                    orient = *oentry.data.i32_ptr;
                                }
                                (api.meta_free)(meta);
                                break;
                            }
                        }
                        (api.meta_free)(meta);
                    }
                }
                (api.mgr_del_ids)(id_list);

                let id = match front_id {
                    Some(id) => id,
                    None => {
                        (api.mgr_delete)(manager);
                        return Err("No front camera found".into());
                    }
                };
                let _ = CACHED_FRONT_CAM.set((id.clone(), orient));
                (id, orient)
            };
            log_i!("Opening front camera id={} orientation={}", cam_id, orientation);

            let slot = Arc::new(FrameSlot {
                orientation,
                latest: Mutex::new((0, None)),
                cvar: Condvar::new(),
            });

            let mut reader: *mut AImageReader = ptr::null_mut();
            if (api.ir_new)(640, 480, AIMAGE_FORMAT_YUV_420_888, 3, &mut reader) != AMEDIA_OK
                || reader.is_null()
            {
                (api.mgr_delete)(manager);
                return Err("AImageReader_new failed".into());
            }

            let mut listener = Box::new(AImageReader_ImageListener {
                context: Arc::as_ptr(&slot) as *mut c_void,
                on_image_available: Some(on_image_available),
            });
            (api.ir_set_listener)(reader, &mut *listener);

            let mut reader_nh: *mut c_void = ptr::null_mut();
            if (api.ir_get_nh)(reader, &mut reader_nh) != AMEDIA_OK || reader_nh.is_null() {
                (api.ir_delete)(reader);
                (api.mgr_delete)(manager);
                return Err("AImageReader_getWindowNativeHandle failed".into());
            }

            let mut dev_cb = Box::new(ACameraDevice_StateCallbacks {
                context: ptr::null_mut(),
                on_disconnected: Some(on_camera_disconnected),
                on_error: Some(on_camera_error),
            });
            let c_cam_id = CString::new(cam_id).unwrap();
            let mut device: *mut ACameraDevice = ptr::null_mut();
            let st = (api.mgr_open)(manager, c_cam_id.as_ptr(), &mut *dev_cb, &mut device);
            if st != ACAMERA_OK || device.is_null() {
                (api.ir_delete)(reader);
                (api.mgr_delete)(manager);
                return Err(format!("ACameraManager_openCamera failed: {}", st));
            }

            let mut container: *mut ACaptureSessionOutputContainer = ptr::null_mut();
            (api.cont_create)(&mut container);
            let mut output: *mut ACaptureSessionOutput = ptr::null_mut();
            (api.out_create)(reader_nh, &mut output);
            (api.cont_add)(container, output);

            let preview_ptr: *const c_void = preview_nh
                .as_ref()
                .map(|p| p.as_ptr())
                .unwrap_or(ptr::null());
            let mut preview_output: *mut ACaptureSessionOutput = ptr::null_mut();
            if !preview_ptr.is_null() {
                let st = (api.out_create)(preview_ptr, &mut preview_output);
                if st == ACAMERA_OK && !preview_output.is_null() {
                    (api.cont_add)(container, preview_output);
                    log_i!("Added previewSurface to capture session!");
                } else {
                    log_w!("ACaptureSessionOutput_create(preview) failed: {}", st);
                    preview_output = ptr::null_mut();
                }
            }

            let sess_cb = Box::new(ACameraCaptureSession_stateCallbacks {
                context: ptr::null_mut(),
                on_closed: None,
                on_ready: None,
                on_active: None,
            });
            let mut session: *mut ACameraCaptureSession = ptr::null_mut();
            let mut st = (api.dev_create_sess)(device, container, &*sess_cb, &mut session);
            // Some vendor camera HALs reject the preview handle combined with our 640x480 YUV
            // ImageReader. Retry with only the ImageReader so enroll/auth still work.
            if (st != ACAMERA_OK || session.is_null()) && !preview_output.is_null() {
                log_w!(
                    "createCaptureSession with preview failed ({}), retrying without preview surface",
                    st
                );
                if !session.is_null() {
                    (api.sess_close)(session);
                    session = ptr::null_mut();
                }
                (api.out_free)(preview_output);
                preview_output = ptr::null_mut();
                (api.cont_free)(container);
                container = ptr::null_mut();
                (api.cont_create)(&mut container);
                (api.cont_add)(container, output);
                st = (api.dev_create_sess)(device, container, &*sess_cb, &mut session);
            }
            if st != ACAMERA_OK || session.is_null() {
                if !preview_output.is_null() {
                    (api.out_free)(preview_output);
                }
                (api.out_free)(output);
                (api.cont_free)(container);
                (api.dev_close)(device);
                (api.ir_delete)(reader);
                (api.mgr_delete)(manager);
                return Err(format!("ACameraDevice_createCaptureSession failed: {}", st));
            }

            let mut request: *mut ACaptureRequest = ptr::null_mut();
            (api.dev_create_req)(device, TEMPLATE_PREVIEW, &mut request);
            // Fixed-focus front camera: AF off, FAST noise reduction, [15, 30] fps.
            let af_off: u8 = 0;
            let nr_fast: u8 = 1;
            let fps: [i32; 2] = [15, 30];
            let _ = (api.req_set_u8)(request, ACAMERA_CONTROL_AF_MODE, 1, &af_off);
            let _ = (api.req_set_u8)(request, ACAMERA_NOISE_REDUCTION_MODE, 1, &nr_fast);
            let _ = (api.req_set_i32)(request, ACAMERA_CONTROL_AE_TARGET_FPS_RANGE, 2, fps.as_ptr());

            let mut target: *mut ACameraOutputTarget = ptr::null_mut();
            (api.target_create)(reader_nh, &mut target);
            (api.req_add_target)(request, target);

            let mut preview_target: *mut ACameraOutputTarget = ptr::null_mut();
            if !preview_ptr.is_null() && !preview_output.is_null() {
                if (api.target_create)(preview_ptr, &mut preview_target) == ACAMERA_OK
                    && !preview_target.is_null()
                {
                    (api.req_add_target)(request, preview_target);
                    log_i!("Added previewSurface target to repeating request!");
                }
            }

            let mut req_arr = [request];
            let st = (api.sess_repeat)(
                session,
                ptr::null_mut(),
                1,
                req_arr.as_mut_ptr(),
                ptr::null_mut(),
            );
            if st != ACAMERA_OK {
                log_w!(
                    "setRepeatingRequest with tuned controls failed ({}), retrying with stock template",
                    st
                );
                if !request.is_null() {
                    (api.req_free)(request);
                    request = ptr::null_mut();
                }
                let rc_req = (api.dev_create_req)(device, TEMPLATE_PREVIEW, &mut request);
                if rc_req == ACAMERA_OK && !request.is_null() {
                    (api.req_add_target)(request, target);
                    if !preview_ptr.is_null() && !preview_output.is_null() && !preview_target.is_null()
                    {
                        (api.req_add_target)(request, preview_target);
                    }
                    let mut retry_arr = [request];
                    let st2 = (api.sess_repeat)(
                        session,
                        ptr::null_mut(),
                        1,
                        retry_arr.as_mut_ptr(),
                        ptr::null_mut(),
                    );
                    if st2 != ACAMERA_OK {
                        log_e!("setRepeatingRequest retry failed: {}", st2);
                    } else {
                        log_i!("setRepeatingRequest retry with stock template succeeded");
                    }
                } else {
                    log_e!("retry createCaptureRequest failed: {}", rc_req);
                }
            }
            log_i!("Front camera ready in {}ms", t_open.elapsed().as_millis());

            Ok(Self {
                manager,
                device,
                session,
                request,
                target,
                preview_target,
                output,
                preview_output,
                container,
                reader,
                slot,
                _preview_nh: preview_nh,
                _listener: listener,
                _dev_cb: dev_cb,
                _sess_cb: sess_cb,
            })
        }
    }

    pub fn next_frame(&self, last_seq: &mut u64, timeout: Duration) -> Option<Nv21Frame> {
        let mut guard = self.slot.latest.lock().unwrap();
        if guard.0 == *last_seq {
            let (g, _) = self.slot.cvar.wait_timeout(guard, timeout).unwrap();
            guard = g;
        }
        if guard.0 > *last_seq {
            *last_seq = guard.0;
            guard.1.take()
        } else {
            None
        }
    }
}

impl Drop for FrontCamera {
    fn drop(&mut self) {
        unsafe {
            if let Some(api) = cam_api() {
                if !self.session.is_null() {
                    let _ = (api.sess_stop)(self.session);
                    (api.sess_close)(self.session);
                }
                if !self.request.is_null() {
                    (api.req_free)(self.request);
                }
                if !self.preview_target.is_null() {
                    (api.target_free)(self.preview_target);
                }
                if !self.target.is_null() {
                    (api.target_free)(self.target);
                }
                if !self.preview_output.is_null() {
                    (api.out_free)(self.preview_output);
                }
                if !self.output.is_null() {
                    (api.out_free)(self.output);
                }
                if !self.container.is_null() {
                    (api.cont_free)(self.container);
                }
                if !self.device.is_null() {
                    let _ = (api.dev_close)(self.device);
                }
                if !self.reader.is_null() {
                    (api.ir_delete)(self.reader);
                }
                if !self.manager.is_null() {
                    (api.mgr_delete)(self.manager);
                }
                log_i!("Front camera closed");
            }
        }
    }
}
