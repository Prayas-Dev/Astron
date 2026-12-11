use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WindowInfo {
    pub title: String,
    pub app: String,
    pub workspace: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PlatformError {
    #[error("operation unsupported on this platform")]
    Unsupported,
    #[error("platform operation failed: {0}")]
    Failed(String),
}

pub trait Platform: Send + Sync {
    fn open_app(&self, app: &str) -> Result<(), PlatformError>;
    fn close_app(&self, app: &str) -> Result<(), PlatformError>;
    fn list_windows(&self) -> Result<Vec<WindowInfo>, PlatformError>;
    fn switch_workspace(&self, n: u32) -> Result<(), PlatformError>;
    fn set_volume(&self, percent: u8) -> Result<(), PlatformError>;
    fn get_volume(&self) -> Result<u8, PlatformError>;
    fn take_screenshot(&self, path: &Path) -> Result<(), PlatformError>;
}

/// Fallback platform adapter returning `PlatformError::Unsupported` for all operations.
#[derive(Debug, Default)]
pub struct UnsupportedPlatform;

impl Platform for UnsupportedPlatform {
    fn open_app(&self, _app: &str) -> Result<(), PlatformError> {
        Err(PlatformError::Unsupported)
    }

    fn close_app(&self, _app: &str) -> Result<(), PlatformError> {
        Err(PlatformError::Unsupported)
    }

    fn list_windows(&self) -> Result<Vec<WindowInfo>, PlatformError> {
        Err(PlatformError::Unsupported)
    }

    fn switch_workspace(&self, _n: u32) -> Result<(), PlatformError> {
        Err(PlatformError::Unsupported)
    }

    fn set_volume(&self, _percent: u8) -> Result<(), PlatformError> {
        Err(PlatformError::Unsupported)
    }

    fn get_volume(&self) -> Result<u8, PlatformError> {
        Err(PlatformError::Unsupported)
    }

    fn take_screenshot(&self, _path: &Path) -> Result<(), PlatformError> {
        Err(PlatformError::Unsupported)
    }
}

/// Detects the active desktop platform adapter.
/// Returns `UnsupportedPlatform` until Phase 3 adds the Linux/Hyprland adapter.
pub fn detect() -> Arc<dyn Platform> {
    Arc::new(UnsupportedPlatform)
}

#[cfg(any(test, feature = "fake"))]
mod fake {
    use super::*;
    use std::sync::Mutex;

    #[derive(Debug, Default)]
    pub struct FakePlatform {
        calls: Mutex<Vec<String>>,
        volume: Mutex<u8>,
        windows: Mutex<Vec<WindowInfo>>,
        active_workspace: Mutex<u32>,
    }

    impl FakePlatform {
        pub fn new() -> Self {
            Self {
                calls: Mutex::new(Vec::new()),
                volume: Mutex::new(50),
                windows: Mutex::new(Vec::new()),
                active_workspace: Mutex::new(1),
            }
        }

        pub fn calls(&self) -> Vec<String> {
            self.calls.lock().expect("fake calls lock").clone()
        }
    }

    impl Platform for FakePlatform {
        fn open_app(&self, app: &str) -> Result<(), PlatformError> {
            self.calls
                .lock()
                .expect("fake calls lock")
                .push(format!("open_app:{app}"));
            let ws = *self.active_workspace.lock().expect("fake ws lock");
            self.windows
                .lock()
                .expect("fake windows lock")
                .push(WindowInfo {
                    title: app.to_string(),
                    app: app.to_string(),
                    workspace: ws,
                });
            Ok(())
        }

        fn close_app(&self, app: &str) -> Result<(), PlatformError> {
            self.calls
                .lock()
                .expect("fake calls lock")
                .push(format!("close_app:{app}"));
            self.windows
                .lock()
                .expect("fake windows lock")
                .retain(|w| !w.app.eq_ignore_ascii_case(app));
            Ok(())
        }

        fn list_windows(&self) -> Result<Vec<WindowInfo>, PlatformError> {
            self.calls
                .lock()
                .expect("fake calls lock")
                .push("list_windows".to_string());
            Ok(self.windows.lock().expect("fake windows lock").clone())
        }

        fn switch_workspace(&self, n: u32) -> Result<(), PlatformError> {
            self.calls
                .lock()
                .expect("fake calls lock")
                .push(format!("switch_workspace:{n}"));
            *self.active_workspace.lock().expect("fake ws lock") = n;
            Ok(())
        }

        fn set_volume(&self, percent: u8) -> Result<(), PlatformError> {
            if percent > 100 {
                return Err(PlatformError::Failed(
                    "volume percent must be 0..=100".to_string(),
                ));
            }
            self.calls
                .lock()
                .expect("fake calls lock")
                .push(format!("set_volume:{percent}"));
            *self.volume.lock().expect("fake volume lock") = percent;
            Ok(())
        }

        fn get_volume(&self) -> Result<u8, PlatformError> {
            self.calls
                .lock()
                .expect("fake calls lock")
                .push("get_volume".to_string());
            Ok(*self.volume.lock().expect("fake volume lock"))
        }

        fn take_screenshot(&self, path: &Path) -> Result<(), PlatformError> {
            self.calls
                .lock()
                .expect("fake calls lock")
                .push(format!("take_screenshot:{}", path.display()));
            Ok(())
        }
    }
}

#[cfg(any(test, feature = "fake"))]
pub use fake::FakePlatform;
