mod audio;
mod engine;
mod font;
mod games;
mod govee_ble;
mod openrgb;
mod sensors;

use audio::AudioVisualizer;
use engine::{
    normalize_target_fps, AppMode, AppStatePayload, DebugPattern, PanelLayout, RgbEngine, VizStyle,
};
use govee_ble::{BleDeviceInfo, GoveeBleManager};
use openrgb::RgbColor;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, State, WebviewWindowBuilder};

pub struct AppState {
    pub engine: Arc<RgbEngine>,
    pub audio: Arc<AudioVisualizer>,
    pub ble: Arc<GoveeBleManager>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct PersistentConfig {
    mode: String,
    brightness: f32,
    color_r: u8,
    color_g: u8,
    color_b: u8,
    led_count: u32,
    audio_sensitivity: f32,
    #[serde(default)]
    marquee_text: Option<String>,
    #[serde(default)]
    marquee_speed: Option<f32>,
    #[serde(default)]
    game_speed: Option<f32>,
    #[serde(default)]
    layout: Option<PanelLayout>,
    #[serde(default)]
    viz_style: Option<String>,
    #[serde(default)]
    target_fps: Option<u32>,
    /// `None` = key absent (default to Zone 1), `Some(None)` = All zones, `Some(Some(z))` = Zone z.
    #[serde(default)]
    target_zone: Option<Option<u32>>,
    #[serde(default)]
    govee_ble_address: Option<String>,
    #[serde(default)]
    govee_ble_name: Option<String>,
}

fn get_app_data_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        let dir = PathBuf::from(&appdata).join("betterrgb");
        let _ = std::fs::create_dir_all(&dir);
        dir
    } else {
        PathBuf::from(".")
    }
}

fn get_config_path() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        let dir = PathBuf::from(&appdata).join("betterrgb");
        let new_file = dir.join("settings.json");
        if !new_file.exists() {
            let legacy_file = PathBuf::from(&appdata)
                .join("aurasync")
                .join("settings.json");
            if legacy_file.exists() {
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::copy(&legacy_file, &new_file);
            }
        }
        let _ = std::fs::create_dir_all(&dir);
        new_file
    } else {
        PathBuf::from("betterrgb_settings.json")
    }
}

fn save_persistent_config_from(
    engine: &Arc<RgbEngine>,
    audio: &Arc<AudioVisualizer>,
    ble: &Arc<GoveeBleManager>,
) {
    let (ble_addr, ble_name) = ble.target_config();
    let data = {
        let cfg = engine.config.lock().unwrap();
        PersistentConfig {
            mode: cfg.mode.as_str().to_string(),
            brightness: cfg.brightness,
            color_r: cfg.static_color.r,
            color_g: cfg.static_color.g,
            color_b: cfg.static_color.b,
            led_count: cfg.led_count,
            audio_sensitivity: audio.get_sensitivity(),
            marquee_text: Some(cfg.marquee_text.clone()),
            marquee_speed: Some(cfg.marquee_speed),
            game_speed: Some(cfg.game_speed),
            layout: Some(cfg.layout),
            viz_style: Some(cfg.viz_style.as_str().to_string()),
            target_fps: Some(cfg.target_fps),
            target_zone: Some(cfg.target_zone),
            govee_ble_address: ble_addr,
            govee_ble_name: ble_name,
        }
    };

    let path = get_config_path();
    let tmp_path = path.with_extension("json.tmp");
    if let Ok(json) = serde_json::to_string_pretty(&data) {
        if std::fs::write(&tmp_path, json).is_ok()
            && std::fs::rename(&tmp_path, &path).is_err()
        {
            let _ = std::fs::copy(&tmp_path, &path);
            let _ = std::fs::remove_file(&tmp_path);
        }
    }
}

fn load_persistent_config(
    engine: &Arc<RgbEngine>,
    audio: &Arc<AudioVisualizer>,
    ble: &Arc<GoveeBleManager>,
) {
    let path = get_config_path();
    let Ok(content) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(cfg) = serde_json::from_str::<PersistentConfig>(&content) else {
        return;
    };

    let target_mode = AppMode::from_str_opt(&cfg.mode).unwrap_or(AppMode::Smart);
    let color = RgbColor::new(cfg.color_r, cfg.color_g, cfg.color_b);
    let b = cfg.brightness.clamp(0.0, 1.0);
    let count = cfg.led_count.clamp(1, 1000);
    let sens = cfg.audio_sensitivity.clamp(0.1, 5.0);
    let layout = cfg.layout.unwrap_or_default();
    let viz_style = cfg
        .viz_style
        .as_deref()
        .and_then(VizStyle::from_str_opt)
        .unwrap_or(VizStyle::Columns);
    let target_fps = cfg.target_fps.map(normalize_target_fps).unwrap_or(60);
    let target_zone = cfg.target_zone.unwrap_or(Some(1));
    let marquee_text = cfg
        .marquee_text
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| "BETTERRGB".into());
    let marquee_speed = cfg.marquee_speed.unwrap_or(14.0).clamp(1.0, 60.0);
    let game_speed = cfg.game_speed.unwrap_or(1.0).clamp(0.25, 4.0);

    if let Ok(mut engine_cfg) = engine.config.lock() {
        engine_cfg.mode = target_mode;
        engine_cfg.brightness = b;
        engine_cfg.static_color = color;
        engine_cfg.led_count = count;
        engine_cfg.layout = layout;
        engine_cfg.viz_style = viz_style;
        engine_cfg.target_fps = target_fps;
        engine_cfg.target_zone = target_zone;
        engine_cfg.marquee_text = marquee_text.clone();
        engine_cfg.marquee_speed = marquee_speed;
        engine_cfg.game_speed = game_speed;
    }

    if let Ok(mut payload) = engine.state_payload.lock() {
        payload.active_mode = target_mode;
        payload.brightness = b;
        payload.static_color = color;
        payload.current_color = color;
        payload.led_count = count;
        payload.audio_sensitivity = sens;
        payload.layout = layout;
        payload.viz_style = viz_style;
        payload.target_fps = target_fps;
        payload.target_zone = target_zone;
        payload.marquee_text = marquee_text;
        payload.marquee_speed = marquee_speed;
        payload.game_speed = game_speed;
    }

    audio.set_sensitivity(sens);
    audio.set_target_fps(target_fps);
    if let Some(addr) = cfg.govee_ble_address.as_deref() {
        let _ = ble.connect(addr, cfg.govee_ble_name.clone());
    }
    log::info!(
        "Loaded persistent betterRGB settings: mode={}, brightness={}, led_count={}, fps={}, sensitivity={}",
        target_mode.as_str(),
        b,
        count,
        target_fps,
        sens
    );
}

#[tauri::command]
fn get_state(state: State<'_, AppState>) -> AppStatePayload {
    let mut payload = state.inner().engine.state_payload.lock().unwrap().clone();
    payload.audio_bands = state.inner().audio.get_bands();
    payload.audio_sensitivity = state.inner().audio.get_sensitivity();
    let ble_snap = state.inner().ble.snapshot();
    payload.ble_connected = ble_snap.connected;
    payload.ble_scanning = ble_snap.scanning;
    payload.ble_device_address = ble_snap.device_address;
    payload.ble_device_name = ble_snap.device_name;
    payload.ble_status = ble_snap.status;
    payload.ble_discovered = ble_snap.discovered;
    payload
}

#[tauri::command]
async fn scan_govee_ble(state: State<'_, AppState>) -> Result<Vec<BleDeviceInfo>, String> {
    let ble = Arc::clone(&state.inner().ble);
    tauri::async_runtime::spawn_blocking(move || ble.scan())
        .await
        .map_err(|e| format!("BLE scan task failed: {}", e))?
}

#[tauri::command]
fn connect_govee_ble(
    address: String,
    name: Option<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.inner().ble.connect(&address, name)?;
    state.inner().engine.notify_config_changed(true);
    Ok(())
}

#[tauri::command]
fn disconnect_govee_ble(state: State<'_, AppState>) -> Result<(), String> {
    state.inner().ble.disconnect();
    state.inner().engine.notify_config_changed(true);
    Ok(())
}

#[tauri::command]
fn set_mode(mode: String, state: State<'_, AppState>) -> Result<(), String> {
    let target_mode =
        AppMode::from_str_opt(&mode).ok_or_else(|| format!("Unknown mode: {}", mode))?;

    {
        let mut cfg = state.inner().engine.config.lock().unwrap();
        cfg.mode = target_mode;
    }
    state.inner().engine.notify_config_changed(true);
    Ok(())
}

#[tauri::command]
fn set_marquee_text(text: String, state: State<'_, AppState>) -> Result<(), String> {
    let cleaned: String = text
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || " .,!?:-_+/'=():<>".contains(*c))
        .take(120)
        .collect();
    {
        let mut cfg = state.inner().engine.config.lock().unwrap();
        cfg.marquee_text = cleaned;
    }
    state.inner().engine.notify_config_changed(true);
    Ok(())
}

#[tauri::command]
fn set_marquee_speed(speed: f32, state: State<'_, AppState>) -> Result<(), String> {
    {
        let mut cfg = state.inner().engine.config.lock().unwrap();
        cfg.marquee_speed = speed.clamp(1.0, 60.0);
    }
    state.inner().engine.notify_config_changed(true);
    Ok(())
}

#[tauri::command]
fn set_game_speed(speed: f32, state: State<'_, AppState>) -> Result<(), String> {
    {
        let mut cfg = state.inner().engine.config.lock().unwrap();
        cfg.game_speed = speed.clamp(0.25, 4.0);
    }
    state.inner().engine.notify_config_changed(true);
    Ok(())
}

#[tauri::command]
fn set_brightness(brightness: f32, state: State<'_, AppState>) -> Result<(), String> {
    {
        let mut cfg = state.inner().engine.config.lock().unwrap();
        cfg.brightness = brightness.clamp(0.0, 1.0);
    }
    state.inner().engine.notify_config_changed(true);
    Ok(())
}

#[tauri::command]
fn set_static_color(r: u8, g: u8, b: u8, state: State<'_, AppState>) -> Result<(), String> {
    {
        let mut cfg = state.inner().engine.config.lock().unwrap();
        cfg.static_color = RgbColor::new(r, g, b);
    }
    state.inner().engine.notify_config_changed(true);
    Ok(())
}

#[tauri::command]
fn set_led_count(count: u32, state: State<'_, AppState>) -> Result<(), String> {
    {
        let mut cfg = state.inner().engine.config.lock().unwrap();
        cfg.led_count = count.clamp(1, 1000);
    }
    state.inner().engine.notify_config_changed(true);
    Ok(())
}

#[tauri::command]
fn set_target_fps(fps: u32, state: State<'_, AppState>) -> Result<u32, String> {
    let normalized = normalize_target_fps(fps);
    {
        let mut cfg = state.inner().engine.config.lock().unwrap();
        cfg.target_fps = normalized;
    }
    state.inner().audio.set_target_fps(normalized);
    state.inner().engine.notify_config_changed(true);
    Ok(normalized)
}

#[tauri::command]
fn set_target_zone(zone: Option<u32>, state: State<'_, AppState>) -> Result<(), String> {
    {
        let mut cfg = state.inner().engine.config.lock().unwrap();
        cfg.target_zone = zone;
    }
    state.inner().engine.notify_config_changed(true);
    Ok(())
}

#[tauri::command]
fn set_sleep_timer(minutes: Option<u32>, state: State<'_, AppState>) -> Result<(), String> {
    {
        let mut cfg = state.inner().engine.config.lock().unwrap();
        cfg.sleep_timer_until = minutes
            .filter(|&m| m > 0)
            .map(|m| Instant::now() + Duration::from_secs(u64::from(m) * 60));
    }
    state.inner().engine.notify_config_changed(false);
    Ok(())
}

#[tauri::command]
fn ping_hardware(state: State<'_, AppState>) -> Result<(), String> {
    {
        let mut cfg = state.inner().engine.config.lock().unwrap();
        cfg.ping_until = Some(Instant::now() + Duration::from_millis(700));
    }
    state.inner().engine.notify_config_changed(false);
    Ok(())
}

#[tauri::command]
fn set_debug_pattern(pattern: String, state: State<'_, AppState>) -> Result<(), String> {
    let parsed = match pattern.to_lowercase().as_str() {
        "off" => DebugPattern::Off,
        "all_white" => DebugPattern::AllWhite,
        "count" => DebugPattern::Count,
        "snake" => DebugPattern::Snake,
        "single" => DebugPattern::Single,
        "tens" => DebugPattern::Tens,
        "halves" => DebugPattern::Halves,
        other => return Err(format!("Unknown debug pattern: {}", other)),
    };
    {
        let mut cfg = state.inner().engine.config.lock().unwrap();
        cfg.debug = parsed;
    }
    state.inner().engine.notify_config_changed(false);
    Ok(())
}

#[tauri::command]
fn set_debug_index(
    index: u32,
    pause: Option<bool>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    {
        let mut cfg = state.inner().engine.config.lock().unwrap();
        cfg.debug_index = index.min(999);
        cfg.debug_jump = true;
        if let Some(p) = pause {
            cfg.debug_paused = p;
        }
    }
    state.inner().engine.notify_config_changed(false);
    Ok(())
}

#[tauri::command]
fn set_debug_paused(paused: bool, state: State<'_, AppState>) -> Result<(), String> {
    {
        let mut cfg = state.inner().engine.config.lock().unwrap();
        cfg.debug_paused = paused;
    }
    state.inner().engine.notify_config_changed(false);
    Ok(())
}

#[tauri::command]
fn set_lane_layout(
    lanes: u32,
    leds_per_lane: u32,
    first_index: u32,
    serpentine: bool,
    bass_at_top: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    {
        let mut cfg = state.inner().engine.config.lock().unwrap();
        cfg.layout = PanelLayout {
            lanes: lanes.clamp(1, 16),
            leds_per_lane: leds_per_lane.clamp(1, 120),
            first_index: first_index.min(63),
            serpentine,
            bass_at_top,
        };
    }
    state.inner().engine.notify_config_changed(true);
    Ok(())
}

#[tauri::command]
fn set_viz_style(style: String, state: State<'_, AppState>) -> Result<(), String> {
    let parsed =
        VizStyle::from_str_opt(&style).ok_or_else(|| format!("Unknown viz style: {}", style))?;
    {
        let mut cfg = state.inner().engine.config.lock().unwrap();
        cfg.viz_style = parsed;
    }
    state.inner().engine.notify_config_changed(true);
    Ok(())
}

#[tauri::command]
fn set_audio_sensitivity(sensitivity: f32, state: State<'_, AppState>) -> Result<(), String> {
    state.inner().audio.set_sensitivity(sensitivity);
    state.inner().engine.notify_config_changed(true);
    Ok(())
}

/// Fast (< 0.1 ms) check whether anything is listening on OpenRGB's TCP port.
///
/// Attempting `TcpStream::connect_timeout` to a closed Windows loopback port
/// waits out the full timeout (~317 ms) due to Windows SYN retries. Binding a
/// transient `TcpListener` on `127.0.0.1:6742` returns immediately: `Ok` means
/// the port is free (not running), `Err(AddrInUse)` means OpenRGB is listening.
pub fn is_openrgb_server_running() -> bool {
    TcpListener::bind(("127.0.0.1", openrgb::ORGB_DEFAULT_PORT)).is_err()
}

/// Prepare a fast scoped OpenRGB config directory under `%APPDATA%\betterrgb\openrgb_fast`.
///
/// OpenRGB's default scan probes ~1,891 detectors including slow serial, network,
/// and Creative SoundBlaster AE-5 probes (~647 ms wasted on this machine). By
/// scoping `OpenRGB.json` to motherboard & standard USB ARGB detectors (and
/// syncing `Configuration.json` / `sizes.ors` so saved zone counts persist),
/// cold OpenRGB server startup drops from ~823 ms to ~150-200 ms.
fn prepare_scoped_openrgb_config() -> Option<PathBuf> {
    let scoped_dir = get_app_data_dir().join("openrgb_fast");
    std::fs::create_dir_all(&scoped_dir).ok()?;

    let user_openrgb_dir = std::env::var("APPDATA")
        .ok()
        .map(|a| PathBuf::from(a).join("OpenRGB"));

    // Preserve user's saved zone sizes (`Configuration.json`, `sizes.ors`) if newer.
    if let Some(ref src_dir) = user_openrgb_dir {
        for fname in ["Configuration.json", "sizes.ors"] {
            let src = src_dir.join(fname);
            let dst = scoped_dir.join(fname);
            if src.is_file() {
                let should_copy = match (std::fs::metadata(&src), std::fs::metadata(&dst)) {
                    (Ok(sm), Ok(dm)) => sm.modified().ok() > dm.modified().ok(),
                    (Ok(_), Err(_)) => true,
                    _ => false,
                };
                if should_copy {
                    let _ = std::fs::copy(&src, &dst);
                }
            }
        }
    }

    let scoped_cfg_path = scoped_dir.join("OpenRGB.json");
    // Build or refresh scoped OpenRGB.json from the user's existing OpenRGB.json when available.
    let source_json: Option<serde_json::Value> = user_openrgb_dir
        .as_ref()
        .map(|d| d.join("OpenRGB.json"))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok());

    if let Some(mut root) = source_json {
        if let Some(dets) = root
            .get_mut("Detectors")
            .and_then(|d| d.get_mut("detectors"))
            .and_then(|m| m.as_object_mut())
        {
            for (name, enabled) in dets.iter_mut() {
                let keep = is_fast_motherboard_detector(name);
                *enabled = serde_json::Value::Bool(keep);
            }
        }
        // Disable I2C/SMBus warning dialog in headless mode.
        if let Some(ui) = root.get_mut("UserInterface").and_then(|u| u.as_object_mut()) {
            ui.insert(
                "disable_detection_warnings".into(),
                serde_json::Value::Bool(true),
            );
        }
        if let Ok(serialized) = serde_json::to_string(&root) {
            let _ = std::fs::write(&scoped_cfg_path, serialized);
            return Some(scoped_dir);
        }
    } else if scoped_cfg_path.is_file() {
        return Some(scoped_dir);
    }

    None
}

/// Skip known slow or blocking probes (SMBus without PawnIO, soundcards, network
/// smart-home bridges) while keeping all standard USB HID motherboards, RAM,
/// peripherals, and ARGB controllers enabled.
fn is_fast_motherboard_detector(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    const SKIP_SUBSTRINGS: &[&str] = &[
        "smbus",
        "soundblaster",
        "creative",
        "geforce",
        "radeon",
        "e1.31",
        "artnet",
        "ddp",
        "philips hue",
        "nanoleaf",
        "yeelight",
        "lifx",
        "kasa",
        "wiz",
        "elgato",
        "serial",
    ];
    !SKIP_SUBSTRINGS.iter().any(|s| lower.contains(s))
}

/// Dynamically locates the OpenRGB executable on any device.
pub fn find_openrgb_executable(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let mut search_dirs = Vec::new();

    if let Ok(res_dir) = app.path().resource_dir() {
        search_dirs.push(res_dir.clone());
        search_dirs.push(res_dir.join("_up_").join("bin"));
        search_dirs.push(res_dir.join("_up_").join("bin").join("OpenRGB"));
        search_dirs.push(res_dir.join("bin"));
        search_dirs.push(res_dir.join("bin").join("OpenRGB"));
    }

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            let mut curr = exe_dir.to_path_buf();
            for _ in 0..5 {
                search_dirs.push(curr.join("bin"));
                search_dirs.push(curr.join("bin").join("OpenRGB"));
                search_dirs.push(curr.join("_up_").join("bin"));
                search_dirs.push(curr.join("_up_").join("bin").join("OpenRGB"));
                if !curr.pop() {
                    break;
                }
            }
        }
    }

    if let Ok(cwd) = std::env::current_dir() {
        search_dirs.push(cwd.join("bin"));
        search_dirs.push(cwd.join("bin").join("OpenRGB"));
        if let Some(parent) = cwd.parent() {
            search_dirs.push(parent.join("bin"));
            search_dirs.push(parent.join("bin").join("OpenRGB"));
        }
    }

    for base in &search_dirs {
        let candidate = base.join("OpenRGB.exe");
        if candidate.is_file() {
            log::info!("Discovered OpenRGB at: {}", candidate.display());
            return Ok(candidate);
        }
    }

    // Common Windows install locations
    for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA", "APPDATA"] {
        if let Ok(dir_str) = std::env::var(var) {
            let base = PathBuf::from(dir_str);
            for rel in [r"OpenRGB\OpenRGB.exe", r"Programs\OpenRGB\OpenRGB.exe"] {
                let candidate = base.join(rel);
                if candidate.is_file() {
                    log::info!("Discovered installed OpenRGB at: {}", candidate.display());
                    return Ok(candidate);
                }
            }
        }
    }

    // System PATH lookup
    if let Some(paths) = std::env::var_os("PATH") {
        for path in std::env::split_paths(&paths) {
            let candidate = path.join("OpenRGB.exe");
            if candidate.is_file() {
                log::info!("Discovered OpenRGB in PATH at: {}", candidate.display());
                return Ok(candidate);
            }
        }
    }

    Err("OpenRGB executable was not found. Please ensure OpenRGB is bundled in the bin folder or installed on the system.".into())
}

/// Spawns OpenRGB in fast headless background server mode.
pub fn launch_openrgb_headless(
    app: &tauri::AppHandle,
    full_scan: bool,
) -> Result<String, String> {
    if is_openrgb_server_running() {
        return Ok("OpenRGB server is already active and listening".into());
    }

    let exe_path = find_openrgb_executable(app)?;
    let working_dir = exe_path
        .parent()
        .ok_or_else(|| "Could not determine OpenRGB directory".to_string())?;

    let mut cmd = Command::new(&exe_path);
    cmd.current_dir(working_dir)
        .arg("--server")
        .arg("--server-port")
        .arg(openrgb::ORGB_DEFAULT_PORT.to_string())
        .arg("--noautoconnect");

    if !full_scan {
        if let Some(scoped_dir) = prepare_scoped_openrgb_config() {
            cmd.arg("--config").arg(scoped_dir);
        }
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    match cmd.spawn() {
        Ok(_) => {
            log::info!(
                "Spawned OpenRGB server ({}) from {}",
                if full_scan { "full scan" } else { "fast scoped" },
                exe_path.display()
            );
            Ok("OpenRGB background server started successfully".into())
        }
        Err(e) => Err(format!("Failed to start OpenRGB: {}", e)),
    }
}

#[tauri::command]
fn launch_openrgb_server(
    full_scan: Option<bool>,
    app: tauri::AppHandle,
) -> Result<String, String> {
    launch_openrgb_headless(&app, full_scan.unwrap_or(false))
}

#[tauri::command]
fn stop_armoury_crate_lighting() -> Result<String, String> {
    let cmd = "Stop-Service -Name 'LightingService' -Force -ErrorAction SilentlyContinue; Stop-Process -Name 'LightingService' -Force -ErrorAction SilentlyContinue";
    let mut command = Command::new("powershell");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let output = command
        .args(["-NoProfile", "-NonInteractive", "-Command", cmd])
        .output()
        .map_err(|e| e.to_string())?;

    if output.status.success() {
        Ok("LightingService paused".into())
    } else {
        Err("Could not pause LightingService (Administrator privileges might be required)".into())
    }
}

#[cfg(windows)]
mod win_autostart {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ, RRF_RT_REG_SZ,
    };

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE_NAME: &str = "betterRGB";

    pub fn is_enabled() -> bool {
        unsafe {
            let subkey = to_wide(RUN_KEY);
            let value = to_wide(VALUE_NAME);
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_READ,
                &mut hkey,
            )
            .is_err()
            {
                return false;
            }
            let mut size = 0u32;
            let exists = RegGetValueW(
                hkey,
                PCWSTR::null(),
                PCWSTR(value.as_ptr()),
                RRF_RT_REG_SZ,
                None,
                None,
                Some(&mut size),
            )
            .is_ok();
            let _ = RegCloseKey(hkey);
            exists
        }
    }

    pub fn set_enabled(enable: bool) -> Result<bool, String> {
        unsafe {
            let subkey = to_wide(RUN_KEY);
            let value = to_wide(VALUE_NAME);
            let mut hkey = HKEY::default();
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_SET_VALUE,
                &mut hkey,
            )
            .ok()
            .map_err(|e| format!("Registry open failed: {}", e))?;

            let result = if enable {
                let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
                // Launch directly into tray with --minimized so Windows boot incurs 0 MB WebView2!
                let reg_val = format!("\"{}\" --minimized", current_exe.to_string_lossy());
                let wide_val = to_wide(&reg_val);
                let byte_slice = std::slice::from_raw_parts(
                    wide_val.as_ptr() as *const u8,
                    wide_val.len() * 2,
                );
                RegSetValueExW(hkey, PCWSTR(value.as_ptr()), 0, REG_SZ, Some(byte_slice))
                    .ok()
                    .map(|_| true)
                    .map_err(|e| format!("Registry write failed: {}", e))
            } else {
                let _ = RegDeleteValueW(hkey, PCWSTR(value.as_ptr()));
                Ok(false)
            };

            let _ = RegCloseKey(hkey);
            result
        }
    }
}

#[tauri::command]
fn get_autostart_status() -> bool {
    #[cfg(windows)]
    {
        win_autostart::is_enabled()
    }
    #[cfg(not(windows))]
    false
}

#[tauri::command]
fn set_autostart(enable: bool) -> Result<bool, String> {
    #[cfg(windows)]
    {
        win_autostart::set_enabled(enable)
    }
    #[cfg(not(windows))]
    {
        let _ = enable;
        Ok(false)
    }
}

/// Destroy the main WebView2 window so idle tray RAM drops by ~430 MB!
fn destroy_main_window(app: &tauri::AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        state.engine.set_ui_visible(false);
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.destroy();
    }
}

/// Open (or recreate lazily) the main WebView2 window from `tauri.conf.json`.
fn open_or_focus_main_window(app: &tauri::AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        state.engine.set_ui_visible(true);
    }

    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }

    if let Some(win_cfg) = app.config().app.windows.first() {
        match WebviewWindowBuilder::from_config(app, win_cfg).and_then(|b| b.build()) {
            Ok(window) => {
                let app_handle = app.clone();
                window.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        // Destroy WebView2 completely on Close (X) to reclaim ~430 MB RAM,
                        // while the Rust RGB engine stays alive in the system tray!
                        api.prevent_close();
                        destroy_main_window(&app_handle);
                    }
                });
                let _ = window.show();
                let _ = window.set_focus();
            }
            Err(e) => {
                log::error!("Failed to recreate main window: {}", e);
            }
        }
    }
}

#[tauri::command]
fn hide_to_tray(app: tauri::AppHandle) {
    destroy_main_window(&app);
}

fn shutdown_cleanly(app: &tauri::AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        if state.engine.take_config_dirty() {
            save_persistent_config_from(&state.engine, &state.audio, &state.ble);
        }
        state.engine.stop();
        state.audio.stop();
        state.ble.stop();
    }
}

#[tauri::command]
fn restart_app(app: tauri::AppHandle) {
    shutdown_cleanly(&app);
    app.restart();
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    shutdown_cleanly(&app);
    app.exit(0);
}

/// Windows single-instance guard + named wake event.
///
/// If an instance is already running (even hidden in the tray with its WebView2
/// destroyed), launching betterRGB a second time signals the named event so the
/// running instance immediately reopens and focuses its window instead of silently
/// doing nothing. Debug (`tauri dev`) and release use distinct names so dev runs
/// are never blocked by an installed release instance in the tray.
#[cfg(windows)]
mod single_instance {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
    use windows::Win32::System::Threading::{
        CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE,
        INFINITE,
    };

    const MUTEX_NAME: &str = if cfg!(debug_assertions) {
        "Local\\betterRGB_Dev_SingleInstance_Mutex"
    } else {
        "Local\\betterRGB_SingleInstance_Mutex"
    };

    const WAKE_EVENT_NAME: &str = if cfg!(debug_assertions) {
        "Local\\betterRGB_Dev_ShowWindow_Event"
    } else {
        "Local\\betterRGB_ShowWindow_Event"
    };

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub struct InstanceGuard {
        mutex: isize,
        wake_event: isize,
    }

    impl InstanceGuard {
        /// Returns `Some(guard)` if we are the primary instance.
        /// If another instance is already running, signals it to show its window and returns `None`.
        pub fn acquire_or_signal() -> Option<Self> {
            let m_name = to_wide(MUTEX_NAME);
            let e_name = to_wide(WAKE_EVENT_NAME);
            unsafe {
                let mutex = CreateMutexW(None, false, PCWSTR(m_name.as_ptr())).ok()?;
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    let _ = CloseHandle(mutex);
                    if let Ok(ev) = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(e_name.as_ptr())) {
                        let _ = SetEvent(ev);
                        let _ = CloseHandle(ev);
                    }
                    return None;
                }
                let wake_event = CreateEventW(None, false, false, PCWSTR(e_name.as_ptr()))
                    .map(|h| h.0 as isize)
                    .unwrap_or(0);
                Some(Self {
                    mutex: mutex.0 as isize,
                    wake_event,
                })
            }
        }

        /// Spawn a zero-CPU background listener that reopens the main window
        /// whenever a second launch signals `WAKE_EVENT_NAME`.
        pub fn spawn_wake_listener(&self, app: tauri::AppHandle) {
            let ev_raw = self.wake_event;
            if ev_raw == 0 {
                return;
            }
            std::thread::spawn(move || {
                let ev = HANDLE(ev_raw as *mut core::ffi::c_void);
                loop {
                    let res = unsafe { WaitForSingleObject(ev, INFINITE) };
                    if res.0 != 0 {
                        break;
                    }
                    // On Windows, Tauri v2's `WebviewWindowBuilder::build()` must NOT be called
                    // inside `run_on_main_thread` once the event loop is running (deadlocks WebView2).
                    // Calling it directly from this background thread lets Tauri dispatch safely.
                    super::open_or_focus_main_window(&app);
                }
            });
        }
    }

    impl Drop for InstanceGuard {
        fn drop(&mut self) {
            unsafe {
                if self.wake_event != 0 {
                    let _ = CloseHandle(HANDLE(self.wake_event as *mut core::ffi::c_void));
                }
                if self.mutex != 0 {
                    let _ = CloseHandle(HANDLE(self.mutex as *mut core::ffi::c_void));
                }
            }
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(windows)]
    let instance_guard = match single_instance::InstanceGuard::acquire_or_signal() {
        Some(g) => Some(Arc::new(g)),
        None => return,
    };
    #[cfg(windows)]
    let instance_guard_for_setup = instance_guard.as_ref().map(Arc::clone);

    let start_minimized = std::env::args().any(|a| a == "--minimized" || a == "--tray");

    let audio = Arc::new(AudioVisualizer::new());
    let ble = Arc::new(GoveeBleManager::new());
    let engine = Arc::new(RgbEngine::new());
    engine.set_ui_visible(!start_minimized);
    load_persistent_config(&engine, &audio, &ble);
    ble.start();

    let engine_for_setup = Arc::clone(&engine);
    let audio_for_setup = Arc::clone(&audio);
    let ble_for_setup = Arc::clone(&ble);

    tauri::Builder::default()
        .manage(AppState { engine, audio, ble })
        .invoke_handler(tauri::generate_handler![
            get_state,
            scan_govee_ble,
            connect_govee_ble,
            disconnect_govee_ble,
            set_mode,
            set_brightness,
            set_static_color,
            set_led_count,
            set_target_fps,
            set_target_zone,
            set_sleep_timer,
            ping_hardware,
            set_debug_pattern,
            set_debug_index,
            set_debug_paused,
            set_lane_layout,
            set_viz_style,
            set_marquee_text,
            set_marquee_speed,
            set_game_speed,
            set_audio_sensitivity,
            launch_openrgb_server,
            stop_armoury_crate_lighting,
            get_autostart_status,
            set_autostart,
            hide_to_tray,
            restart_app,
            quit_app
        ])
        .setup(move |app| {
            #[cfg(windows)]
            if let Some(ref guard) = instance_guard_for_setup {
                guard.spawn_wake_listener(app.handle().clone());
            }

            // Immediately spawn OpenRGB if port 6742 isn't already bound (< 0.1 ms check, zero sleep!).
            let app_handle_openrgb = app.handle().clone();
            std::thread::spawn(move || {
                if !is_openrgb_server_running() {
                    match launch_openrgb_headless(&app_handle_openrgb, false) {
                        Ok(msg) => log::info!("OpenRGB auto-start: {}", msg),
                        Err(e) => log::warn!("OpenRGB auto-start notice: {}", e),
                    }
                }
            });

            // Start the Rust RGB tick engine with debounced disk flush callback.
            let flush_engine = Arc::clone(&engine_for_setup);
            let flush_audio = Arc::clone(&audio_for_setup);
            let flush_ble = Arc::clone(&ble_for_setup);
            let flush_cb: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
                save_persistent_config_from(&flush_engine, &flush_audio, &flush_ble);
            });
            engine_for_setup.start(
                Arc::clone(&audio_for_setup),
                Arc::clone(&ble_for_setup),
                app.handle().clone(),
                flush_cb,
            );

            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }

            // System Tray Menu & Setup
            let show_i = MenuItem::with_id(app, "show", "Open betterRGB", true, None::<&str>)?;
            let hide_i = MenuItem::with_id(app, "hide", "Hide to Tray", true, None::<&str>)?;
            let power_i = MenuItem::with_id(
                app,
                "toggle_power",
                "Toggle Lighting On / Off",
                true,
                None::<&str>,
            )?;
            let restart_i =
                MenuItem::with_id(app, "restart", "Restart betterRGB", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit betterRGB", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &hide_i, &power_i, &restart_i, &quit_i])?;

            if let Some(icon) = app.default_window_icon() {
                let tray = TrayIconBuilder::new()
                    .icon(icon.clone())
                    .menu(&menu)
                    .show_menu_on_left_click(false)
                    .tooltip("betterRGB — Smart ARGB Controller")
                    .on_menu_event(move |app, event| match event.id.as_ref() {
                        "restart" => {
                            shutdown_cleanly(app);
                            app.restart();
                        }
                        "quit" => {
                            shutdown_cleanly(app);
                            app.exit(0);
                        }
                        "show" => {
                            let app_clone = app.clone();
                            std::thread::spawn(move || open_or_focus_main_window(&app_clone));
                        }
                        "hide" => destroy_main_window(app),
                        "toggle_power" => {
                            if let Some(state) = app.try_state::<AppState>() {
                                {
                                    let mut cfg = state.engine.config.lock().unwrap();
                                    if cfg.mode == AppMode::Off {
                                        cfg.mode = AppMode::Smart;
                                    } else {
                                        cfg.mode = AppMode::Off;
                                    }
                                }
                                state.engine.notify_config_changed(true);
                            }
                        }
                        _ => {}
                    })
                    .on_tray_icon_event(|tray, event| {
                        if let TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = event
                        {
                            let app = tray.app_handle();
                            if app.get_webview_window("main").is_some() {
                                destroy_main_window(app);
                            } else {
                                let app_clone = app.clone();
                                std::thread::spawn(move || open_or_focus_main_window(&app_clone));
                            }
                        }
                    })
                    .build(app)?;

                std::mem::forget(tray);
            }

            // Create the main UI window unless started with `--minimized` (Windows autostart).
            if !start_minimized {
                open_or_focus_main_window(app.handle());
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app_handle, event| {
            // Keep the Rust background engine alive in the tray when the WebView2
            // window is destroyed on close-to-tray!
            if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
                if code.is_none() {
                    api.prevent_exit();
                } else {
                    shutdown_cleanly(app_handle);
                }
            }
        });
}
