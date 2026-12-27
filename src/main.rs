mod aidl_face;
mod binder_ffi;
mod camera;
mod crt;
mod log;
mod recognizer;

use std::path::Path;
use std::sync::Arc;

use aidl_face::{register_face_service, HalState};
use binder_ffi::{ABinderProcess_joinThreadPool, ABinderProcess_setThreadPoolMaxThreadCount, ABinderProcess_startThreadPool};
use recognizer::FaceRecognizer;

fn env_any(keys: &[&str], default: &str) -> String {
    keys.iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .unwrap_or_else(|| default.to_string())
}

fn main() {
    log_i!("Starting Evergreen (POCO M4 Pro 5G / MT6833) Rust Face Unlock HAL (AIDL V3, standard android.hardware.biometrics.face-service)...");

    let lib_dir_env = env_any(
        &["EVERGREEN_FACE_LIB_DIR", "TAPAS_FACE_LIB_DIR"],
        "/vendor/lib64/face",
    );
    let store_dir_env = env_any(
        &["EVERGREEN_FACE_STORE_DIR", "TAPAS_FACE_STORE_DIR"],
        "/data/vendor/face",
    );
    let lib_dir = Path::new(&lib_dir_env);
    let store_dir = Path::new(&store_dir_env);

    let rec = match FaceRecognizer::load(lib_dir, store_dir) {
        Ok(r) => r,
        Err(e) => {
            log_e!("Failed to initialize FaceRecognizer: {}", e);
            std::process::exit(1);
        }
    };

    unsafe {
        ABinderProcess_setThreadPoolMaxThreadCount(4);
        ABinderProcess_startThreadPool();
    }

    let state = Arc::new(HalState::new(rec));
    if let Err(e) = register_face_service(state) {
        log_e!("Failed to register IFace/default: {}", e);
        std::process::exit(1);
    }

    log_i!("Evergreen Face HAL running and ready.");
    unsafe {
        ABinderProcess_joinThreadPool();
    }
}
