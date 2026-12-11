use serde::Serialize;
use std::ffi::OsStr;
use std::path::PathBuf;
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

/// Desktop/Wayland/Hyprland tools checked by `astra doctor`.
pub const REQUIRED_TOOLS: &[&str] = &["hyprctl", "wtype", "ydotool", "grim", "slurp", "wpctl"];

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct OsInfo {
    pub name: String,
    pub version: String,
    pub arch: String,
    pub family: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CpuInfo {
    pub model: String,
    pub physical_cores: usize,
    pub logical_cores: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MemoryInfo {
    pub total_bytes: u64,
    pub available_bytes: u64,
}

impl MemoryInfo {
    pub fn total_mib(&self) -> u64 {
        self.total_bytes / (1024 * 1024)
    }

    pub fn available_mib(&self) -> u64 {
        self.available_bytes / (1024 * 1024)
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SessionEnv {
    pub xdg_session_type: Option<String>,
    pub xdg_current_desktop: Option<String>,
    pub wayland_display: Option<String>,
    pub hyprland_instance_signature: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ToolStatus {
    pub name: String,
    pub found: bool,
    pub path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Capabilities {
    pub os: OsInfo,
    pub cpu: CpuInfo,
    pub memory: MemoryInfo,
    pub session: SessionEnv,
    pub tools: Vec<ToolStatus>,
}

/// Detects host hardware and capabilities using the real process environment and `PATH`.
pub fn detect_capabilities() -> Capabilities {
    let path_env = std::env::var_os("PATH");
    detect_capabilities_with(|key| std::env::var(key).ok(), path_env.as_deref())
}

/// Pure capability detection over an injected environment lookup and `PATH`.
pub fn detect_capabilities_with<F>(env_get: F, path_env: Option<&OsStr>) -> Capabilities
where
    F: Fn(&str) -> Option<String>,
{
    let mut sys = System::new_with_specifics(
        RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::nothing())
            .with_memory(MemoryRefreshKind::everything()),
    );
    sys.refresh_memory();

    let os = OsInfo {
        name: System::name().unwrap_or_else(|| std::env::consts::OS.to_string()),
        version: System::os_version().unwrap_or_else(|| "unknown".to_string()),
        arch: std::env::consts::ARCH.to_string(),
        family: std::env::consts::FAMILY.to_string(),
    };

    let model = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string());

    let cpu = CpuInfo {
        model,
        physical_cores: sys.physical_core_count().unwrap_or(0),
        logical_cores: sys.cpus().len(),
    };

    let memory = MemoryInfo {
        total_bytes: sys.total_memory(),
        available_bytes: sys.available_memory(),
    };

    let non_empty = |key: &str| env_get(key).filter(|v| !v.is_empty());

    let session = SessionEnv {
        xdg_session_type: non_empty("XDG_SESSION_TYPE"),
        xdg_current_desktop: non_empty("XDG_CURRENT_DESKTOP"),
        wayland_display: non_empty("WAYLAND_DISPLAY"),
        hyprland_instance_signature: non_empty("HYPRLAND_INSTANCE_SIGNATURE"),
    };

    let tools = detect_tools_in_path(REQUIRED_TOOLS, path_env);

    Capabilities {
        os,
        cpu,
        memory,
        session,
        tools,
    }
}

/// Checks whether each named tool exists as an executable in `path_env`.
pub fn detect_tools_in_path(names: &[&str], path_env: Option<&OsStr>) -> Vec<ToolStatus> {
    let dirs: Vec<PathBuf> = path_env
        .map(|p| std::env::split_paths(p).collect())
        .unwrap_or_default();

    names
        .iter()
        .map(|&name| {
            let found_path = find_executable_in_dirs(name, &dirs);
            ToolStatus {
                name: name.to_string(),
                found: found_path.is_some(),
                path: found_path,
            }
        })
        .collect()
}

fn find_executable_in_dirs(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    for dir in dirs {
        if !dir.is_dir() {
            continue;
        }
        #[cfg(windows)]
        {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
            for ext in ["exe", "cmd", "bat"] {
                let with_ext = dir.join(format!("{name}.{ext}"));
                if with_ext.is_file() {
                    return Some(with_ext);
                }
            }
        }
        #[cfg(not(windows))]
        {
            let candidate = dir.join(name);
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn is_executable_file(path: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    match std::fs::metadata(path) {
        Ok(meta) => meta.is_file() && (meta.permissions().mode() & 0o111 != 0),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(label: &str) -> Self {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("astra_cap_{label}_{}_{n}", std::process::id()));
            fs::create_dir_all(&path).expect("create temp test dir");
            Self(path)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn detect_capabilities_reads_injected_env_and_path() {
        let dir = TestDir::new("fake_env");
        #[cfg(windows)]
        let present = ["hyprctl.exe", "grim.exe", "wpctl.exe"];
        #[cfg(not(windows))]
        let present = ["hyprctl", "grim", "wpctl"];

        for bin in present {
            let bin_path = dir.0.join(bin);
            fs::write(&bin_path, b"mock").expect("write mock binary");
            #[cfg(not(windows))]
            {
                use std::os::unix::fs::PermissionsExt;
                let mut perms = fs::metadata(&bin_path).unwrap().permissions();
                perms.set_mode(0o755);
                fs::set_permissions(&bin_path, perms).unwrap();
            }
        }

        let mut env = HashMap::new();
        env.insert("XDG_SESSION_TYPE", "wayland");
        env.insert("XDG_CURRENT_DESKTOP", "Hyprland");
        env.insert("WAYLAND_DISPLAY", "wayland-1");
        env.insert("HYPRLAND_INSTANCE_SIGNATURE", "sig-123");

        let joined_path = std::env::join_paths([&dir.0]).expect("join path");
        let caps = detect_capabilities_with(
            |k| env.get(k).map(|v| (*v).to_string()),
            Some(joined_path.as_os_str()),
        );

        assert!(!caps.os.name.is_empty());
        assert!(caps.cpu.logical_cores >= 1);
        assert!(caps.memory.total_bytes > 0);
        assert_eq!(caps.session.xdg_session_type.as_deref(), Some("wayland"));
        assert_eq!(
            caps.session.xdg_current_desktop.as_deref(),
            Some("Hyprland")
        );
        assert_eq!(caps.session.wayland_display.as_deref(), Some("wayland-1"));
        assert_eq!(
            caps.session.hyprland_instance_signature.as_deref(),
            Some("sig-123")
        );

        let hyprctl = caps.tools.iter().find(|t| t.name == "hyprctl").unwrap();
        assert!(hyprctl.found);
        assert!(hyprctl.path.is_some());

        let wtype = caps.tools.iter().find(|t| t.name == "wtype").unwrap();
        assert!(!wtype.found);
        assert!(wtype.path.is_none());

        let ydotool = caps.tools.iter().find(|t| t.name == "ydotool").unwrap();
        assert!(!ydotool.found);
        assert!(ydotool.path.is_none());

        let slurp = caps.tools.iter().find(|t| t.name == "slurp").unwrap();
        assert!(!slurp.found);
        assert!(slurp.path.is_none());
    }

    #[test]
    fn detect_capabilities_handles_missing_env_and_empty_path() {
        let caps = detect_capabilities_with(|_| None, None);
        assert!(caps.session.xdg_session_type.is_none());
        assert!(caps.session.xdg_current_desktop.is_none());
        assert!(caps.session.wayland_display.is_none());
        assert!(caps.session.hyprland_instance_signature.is_none());
        assert_eq!(caps.tools.len(), REQUIRED_TOOLS.len());
        assert!(caps.tools.iter().all(|t| !t.found && t.path.is_none()));
    }
}
