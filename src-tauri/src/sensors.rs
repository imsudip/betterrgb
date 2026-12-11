use sysinfo::{Components, System};
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
};

/// Hardware CPU load and temperature reader.
///
/// Initialization of `sysinfo::System` + `Components` costs ~774 ms on Windows
/// (mostly WMI thermal zone probing), so `HardwareSensors::new()` is completely
/// lazy and defers that cost until metrics are actually requested.
pub struct HardwareSensors {
    sys: Option<System>,
    components: Option<Components>,
    has_cpu_sensors: bool,
}

impl HardwareSensors {
    /// Zero-cost constructor — performs no OS/WMI queries on the startup path.
    pub fn new() -> Self {
        Self {
            sys: None,
            components: None,
            has_cpu_sensors: true,
        }
    }

    fn ensure_initialized(&mut self) {
        if self.sys.is_none() {
            let mut sys = System::new();
            sys.refresh_cpu_usage();
            self.sys = Some(sys);
        }
        if self.components.is_none() {
            let components = Components::new_with_refreshed_list();
            // If the machine exposes zero thermal components (very common on
            // Windows without a kernel thermal driver), remember that so we
            // don't keep paying WMI refresh overhead every second.
            self.has_cpu_sensors = components.iter().any(|c| is_cpu_label(c.label()));
            self.components = Some(components);
        }
    }

    /// Read CPU load and package temperature.
    ///
    /// Returns `None` for temperature when no genuine CPU/package sensor exists.
    pub fn get_metrics(&mut self) -> (f32, Option<f32>) {
        self.ensure_initialized();

        let cpu_usage = if let Some(ref mut sys) = self.sys {
            sys.refresh_cpu_usage();
            sys.global_cpu_usage()
        } else {
            0.0
        };

        let mut max_temp: Option<f32> = None;
        if self.has_cpu_sensors {
            if let Some(ref mut components) = self.components {
                components.refresh(false);
                for c in components.iter() {
                    if is_cpu_label(c.label()) {
                        if let Some(t) = c.temperature() {
                            if t.is_finite() && t > 1.0 {
                                max_temp = Some(max_temp.map_or(t, |m: f32| m.max(t)));
                            }
                        }
                    }
                }
            }
        }

        (cpu_usage, max_temp)
    }
}

fn is_cpu_label(label: &str) -> bool {
    let lower = label.to_ascii_lowercase();
    lower.contains("cpu")
        || lower.contains("core")
        || lower.contains("package")
        || lower.contains("tctl")
        || lower.contains("tdie")
        || lower.contains("k10temp")
        || lower.contains("coretemp")
}

pub struct ActiveWindowInfo {
    pub title: String,
    pub process_name: String,
    pub is_coding: bool,
    pub is_gaming: bool,
}

const CODING_TOKENS: &[&str] = &[
    "code.exe",
    "cursor.exe",
    "devenv.exe",
    "pycharm",
    "clion",
    "webstorm",
    "idea64",
    "sublime",
    "notepad++",
    "windowsterminal.exe",
    "powershell.exe",
    "cmd.exe",
    "github desktop",
    "visual studio",
    "neovim",
    "nvim",
];

const GAMING_TOKENS: &[&str] = &[
    "steam.exe",
    "epicgameslauncher",
    "riotclient",
    "valorant",
    "cs2.exe",
    "overwatch",
    "dota2.exe",
    "league of legends",
    "cyberpunk2077",
    "rdr2",
    "gta5.exe",
    "cod.exe",
    "minecraft",
    "fortnite",
];

/// Lightweight foreground window tracker using native Win32 APIs directly
/// (`QueryFullProcessImageNameW` takes ~20 us vs ~3,630 us for `sysinfo`).
pub struct ActiveWindowTracker {
    cached_pid: u32,
    cached_name: String,
}

impl ActiveWindowTracker {
    pub fn new() -> Self {
        Self {
            cached_pid: 0,
            cached_name: String::new(),
        }
    }

    pub fn get_active_window_info(&mut self) -> ActiveWindowInfo {
        unsafe {
            let hwnd: HWND = GetForegroundWindow();
            if hwnd.0.is_null() {
                return ActiveWindowInfo {
                    title: String::new(),
                    process_name: String::new(),
                    is_coding: false,
                    is_gaming: false,
                };
            }

            let mut buffer = [0u16; 512];
            let len = GetWindowTextW(hwnd, &mut buffer);
            let title = if len > 0 {
                String::from_utf16_lossy(&buffer[..len as usize])
            } else {
                String::new()
            };

            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));

            // Only query the OS when the foreground PID actually changes.
            if pid != self.cached_pid {
                self.cached_pid = pid;
                self.cached_name.clear();
                if pid > 0 {
                    if let Some(name) = query_process_exe_name(pid) {
                        self.cached_name = name;
                    }
                }
            }
            let process_name = self.cached_name.clone();

            let proc_lower = process_name.to_lowercase();
            let title_lower = title.to_lowercase();

            let is_coding = CODING_TOKENS
                .iter()
                .any(|&token| proc_lower.contains(token) || title_lower.contains(token));
            let is_gaming = GAMING_TOKENS
                .iter()
                .any(|&token| proc_lower.contains(token) || title_lower.contains(token));

            ActiveWindowInfo {
                title,
                process_name,
                is_coding,
                is_gaming,
            }
        }
    }
}

/// Extract the executable filename (e.g. `"Code.exe"`) for a PID via Win32
/// `QueryFullProcessImageNameW`. ~180x faster than `sysinfo::refresh_processes`.
fn query_process_exe_name(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);

        if !ok || len == 0 {
            return None;
        }
        let full_path = String::from_utf16_lossy(&buf[..len as usize]);
        let name = full_path
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&full_path)
            .to_string();
        Some(name)
    }
}
