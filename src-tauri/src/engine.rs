use crate::audio::{AudioVisualizer, NUM_BANDS};
use crate::font;
use crate::govee_ble::{BleDeviceInfo, GoveeBleManager};
use crate::openrgb::{DeviceInfo, OpenRgbClient, RgbColor, ORGB_DEFAULT_PORT};
use crate::sensors::{ActiveWindowTracker, HardwareSensors};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Mutex,
};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tauri::Emitter;

#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, HANDLE};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    CreateEventW, CreateWaitableTimerExW, SetEvent, SetWaitableTimer, WaitForMultipleObjects,
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
};

#[cfg(windows)]
const TIMER_ALL_ACCESS: u32 = 0x001F_0003;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppMode {
    Smart,      // Auto-reacts: coding -> dim cool, gaming -> thermal, music -> visualizer, idle -> breathing
    Thermal,    // Direct hardware temperature to color mapping
    Visualizer, // React to audio beats/frequencies
    Coding,     // Force coding mode (dim cool focus cyan/blue)
    Gaming,     // Force gaming aggressive profile
    Static,     // Solid color
    Breathing,  // Smooth pulsing
    Rainbow,    // Moving spectrum
    AppSync,    // Adaptive foreground app logo/icon glow
    Text,       // Scrolling marquee message across the panel
    Snake,      // Self-playing snake demo
    Tetris,     // Self-playing tetris demo
    Off,        // All LEDs zero
}

impl AppMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Smart => "smart",
            Self::Thermal => "thermal",
            Self::Visualizer => "visualizer",
            Self::Coding => "coding",
            Self::Gaming => "gaming",
            Self::Static => "static",
            Self::Breathing => "breathing",
            Self::Rainbow => "rainbow",
            Self::AppSync => "appsync",
            Self::Text => "text",
            Self::Snake => "snake",
            Self::Tetris => "tetris",
            Self::Off => "off",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "smart" => Some(Self::Smart),
            "thermal" => Some(Self::Thermal),
            "visualizer" => Some(Self::Visualizer),
            "coding" => Some(Self::Coding),
            "gaming" => Some(Self::Gaming),
            "static" => Some(Self::Static),
            "breathing" => Some(Self::Breathing),
            "rainbow" => Some(Self::Rainbow),
            "appsync" => Some(Self::AppSync),
            "text" => Some(Self::Text),
            "snake" => Some(Self::Snake),
            "tetris" => Some(Self::Tetris),
            "off" => Some(Self::Off),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppStatePayload {
    /// Monotonic version counter bumped on every UI-visible state change.
    pub state_version: u64,
    pub connected: bool,
    pub active_mode: AppMode,
    pub brightness: f32, // 0.0 - 1.0
    pub static_color: RgbColor,
    pub current_color: RgbColor,
    pub cpu_usage: f32,
    pub cpu_temp: Option<f32>,
    pub active_app: String,
    pub is_coding_detected: bool,
    pub is_gaming_detected: bool,
    pub devices: Vec<DeviceInfo>,
    pub led_count: u32,
    pub audio_bands: Vec<f32>,
    pub audio_sensitivity: f32,
    pub app_color: RgbColor,
    pub debug: DebugPattern,
    pub debug_index: u32,
    pub debug_paused: bool,
    pub layout: PanelLayout,
    pub viz_style: VizStyle,
    pub marquee_text: String,
    pub marquee_speed: f32,
    /// Play-speed multiplier for the game demos.
    pub game_speed: f32,
    /// Configured target refresh rate (30, 60, or 120 FPS).
    pub target_fps: u32,
    /// Measured live hardware tick rate (frames per second).
    pub actual_fps: f32,
    /// Selected addressable zone ID, or `None` to drive all addressable zones.
    pub target_zone: Option<u32>,
    /// Remaining seconds on the Rust-managed sleep timer, if active.
    pub sleep_timer_remaining_secs: Option<u32>,
    /// Native Govee BLE strip connection status & discovered devices.
    pub ble_connected: bool,
    pub ble_scanning: bool,
    pub ble_device_address: Option<String>,
    pub ble_device_name: Option<String>,
    pub ble_status: String,
    pub ble_discovered: Vec<BleDeviceInfo>,
}

/// Diagnostic test patterns used by the Debug page to characterise the hardware.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DebugPattern {
    Off,
    AllWhite,
    Count,
    Snake,
    Single,
    Tens,
    Halves,
}

/// Visual style for the audio visualizer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VizStyle {
    Columns,
    Rows,
    Bloom,
}

impl VizStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Columns => "columns",
            Self::Rows => "rows",
            Self::Bloom => "bloom",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "columns" => Some(Self::Columns),
            "rows" => Some(Self::Rows),
            "bloom" => Some(Self::Bloom),
            _ => None,
        }
    }
}

/// Physical arrangement of the LEDs as a grid within a single addressable zone.
///
/// Confirmed for this fan: 3 lanes (columns) of 13 LEDs (rows) = 39 LEDs on
/// Addressable RGB Header 1, running bottom to top. Because zone updates are
/// 0-based within each header, `first_index` defaults to `0` (index 0 of Zone 0
/// on the motherboard is the separate SMD LED, handled independently).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanelLayout {
    pub lanes: u32,
    pub leds_per_lane: u32,
    pub first_index: u32,
    pub serpentine: bool,
    pub bass_at_top: bool,
}

impl Default for PanelLayout {
    fn default() -> Self {
        Self {
            lanes: 3,
            leds_per_lane: 13,
            first_index: 0,
            serpentine: false,
            bass_at_top: false,
        }
    }
}

impl PanelLayout {
    pub fn total_slots(&self) -> u32 {
        self.first_index + self.lanes * self.leds_per_lane
    }

    /// Convert a grid coordinate to a 0-based strip index within the header.
    /// `row` 0 is the bottom; `col` 0 is the first lane.
    pub fn index_of(&self, row: u32, col: u32) -> Option<u32> {
        if row >= self.leds_per_lane || col >= self.lanes {
            return None;
        }
        let r = if self.serpentine && col % 2 == 1 {
            self.leds_per_lane - 1 - row
        } else {
            row
        };
        Some(self.first_index + col * self.leds_per_lane + r)
    }
}

/// Render a grid effect into a reusable strip frame buffer (zero allocations
/// once `out` has sufficient capacity).
pub fn render_grid_into<F>(layout: &PanelLayout, led_count: u32, out: &mut Vec<RgbColor>, f: F)
where
    F: Fn(u32, u32) -> RgbColor,
{
    out.clear();
    out.resize(led_count as usize, RgbColor::BLACK);
    for col in 0..layout.lanes {
        for row in 0..layout.leds_per_lane {
            if let Some(idx) = layout.index_of(row, col) {
                if let Some(slot) = out.get_mut(idx as usize) {
                    *slot = f(row, col);
                }
            }
        }
    }
}

pub fn normalize_target_fps(fps: u32) -> u32 {
    match fps {
        0..=44 => 30,
        45..=89 => 60,
        _ => 120,
    }
}

pub struct EngineConfig {
    pub mode: AppMode,
    pub brightness: f32,
    pub static_color: RgbColor,
    pub led_count: u32,
    pub speed: f32,
    pub debug: DebugPattern,
    pub debug_index: u32,
    pub debug_paused: bool,
    pub debug_jump: bool,
    pub layout: PanelLayout,
    pub viz_style: VizStyle,
    pub marquee_text: String,
    pub marquee_speed: f32,
    pub game_speed: f32,
    pub target_fps: u32,
    /// Optional zone ID to drive exclusively (dramatically reduces USB HID
    /// packet count on multi-header motherboards). `None` drives all headers.
    pub target_zone: Option<u32>,
    /// Rust-managed auto-off deadline so sleep timer works even when WebView2 is destroyed.
    pub sleep_timer_until: Option<Instant>,
    /// Non-destructive hardware white flash deadline.
    pub ping_until: Option<Instant>,
}

/// Cross-thread wakeup signal so the engine exits idle sleeps (< 1 ms latency)
/// whenever settings change or shutdown is requested.
struct WakeSignal {
    #[cfg(windows)]
    event: isize,
}

impl WakeSignal {
    fn new() -> Self {
        #[cfg(windows)]
        {
            let h = unsafe { CreateEventW(None, false, false, None) }
                .map(|h| h.0 as isize)
                .unwrap_or(0);
            Self { event: h }
        }
        #[cfg(not(windows))]
        Self {}
    }

    fn notify(&self) {
        #[cfg(windows)]
        if self.event != 0 {
            unsafe {
                let _ = SetEvent(HANDLE(self.event as *mut core::ffi::c_void));
            }
        }
    }
}

impl Drop for WakeSignal {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.event != 0 {
            unsafe {
                let _ = CloseHandle(HANDLE(self.event as *mut core::ffi::c_void));
            }
            self.event = 0;
        }
    }
}

/// High-resolution waitable timer + wake-event sleeper.
///
/// Gives sub-millisecond frame pacing (60 / 120 FPS) on Windows without calling
/// `timeBeginPeriod(1)` globally, while allowing instant interruption on config
/// edits or app exit.
struct HighResPacer {
    #[cfg(windows)]
    timer: isize,
}

impl HighResPacer {
    fn new() -> Self {
        #[cfg(windows)]
        {
            let h = unsafe {
                CreateWaitableTimerExW(
                    None,
                    None,
                    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                    TIMER_ALL_ACCESS,
                )
            }
            .map(|h| h.0 as isize)
            .unwrap_or(0);
            Self { timer: h }
        }
        #[cfg(not(windows))]
        Self {}
    }

    fn wait(&self, duration: Duration, wake: &WakeSignal) {
        if duration.is_zero() {
            return;
        }
        #[cfg(windows)]
        if self.timer != 0 {
            // Relative due time in negative 100-nanosecond intervals.
            let ticks_100ns = -((duration.as_nanos() / 100).max(1) as i64);
            let timer_h = HANDLE(self.timer as *mut core::ffi::c_void);
            let ok = unsafe { SetWaitableTimer(timer_h, &ticks_100ns, 0, None, None, false) };
            if ok.is_ok() {
                if wake.event != 0 {
                    let handles = [timer_h, HANDLE(wake.event as *mut core::ffi::c_void)];
                    let _ = unsafe { WaitForMultipleObjects(&handles, false, u32::MAX) };
                } else {
                    let handles = [timer_h];
                    let _ = unsafe { WaitForMultipleObjects(&handles, false, u32::MAX) };
                }
                return;
            }
        }
        let _ = wake;
        std::thread::sleep(duration);
    }
}

impl Drop for HighResPacer {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.timer != 0 {
            unsafe {
                let _ = CloseHandle(HANDLE(self.timer as *mut core::ffi::c_void));
            }
            self.timer = 0;
        }
    }
}

pub struct RgbEngine {
    pub config: Arc<Mutex<EngineConfig>>,
    pub state_payload: Arc<Mutex<AppStatePayload>>,
    running: Arc<AtomicBool>,
    /// True while the main WebView window exists and is visible. Gates high-rate
    /// `audio-bands` / `game-frame` IPC emissions and idle sensor polling.
    ui_visible: Arc<AtomicBool>,
    /// Bumped whenever settings change and need debounced persistence to disk.
    config_dirty: Arc<AtomicBool>,
    state_version: Arc<AtomicU64>,
    wake: Arc<WakeSignal>,
    thread_handle: Mutex<Option<JoinHandle<()>>>,
}

impl RgbEngine {
    pub fn new() -> Self {
        let initial_layout = PanelLayout::default();
        let initial_led_count = initial_layout.total_slots(); // 39

        let initial_config = EngineConfig {
            mode: AppMode::Smart,
            brightness: 0.8,
            static_color: RgbColor::new(0, 210, 255),
            led_count: initial_led_count,
            speed: 1.0,
            debug: DebugPattern::Off,
            debug_index: 0,
            debug_paused: false,
            debug_jump: false,
            layout: initial_layout,
            viz_style: VizStyle::Columns,
            marquee_text: "BETTERRGB".into(),
            marquee_speed: 14.0,
            game_speed: 1.0,
            target_fps: 60,
            target_zone: Some(1), // Default to Header 1 on multi-zone boards (2 HID pkts/frame)
            sleep_timer_until: None,
            ping_until: None,
        };

        let initial_payload = AppStatePayload {
            state_version: 1,
            connected: false,
            active_mode: AppMode::Smart,
            brightness: 0.8,
            static_color: RgbColor::new(0, 210, 255),
            current_color: RgbColor::new(0, 210, 255),
            cpu_usage: 0.0,
            cpu_temp: None,
            active_app: "Desktop".into(),
            is_coding_detected: false,
            is_gaming_detected: false,
            devices: Vec::new(),
            led_count: initial_led_count,
            audio_bands: vec![0.0; NUM_BANDS],
            audio_sensitivity: 1.0,
            app_color: RgbColor::new(0, 210, 255),
            debug: DebugPattern::Off,
            debug_index: 0,
            debug_paused: false,
            layout: initial_layout,
            viz_style: VizStyle::Columns,
            marquee_text: "BETTERRGB".into(),
            marquee_speed: 14.0,
            game_speed: 1.0,
            target_fps: 60,
            actual_fps: 0.0,
            target_zone: Some(1),
            sleep_timer_remaining_secs: None,
            ble_connected: false,
            ble_scanning: false,
            ble_device_address: None,
            ble_device_name: None,
            ble_status: "Idle".into(),
            ble_discovered: Vec::new(),
        };

        Self {
            config: Arc::new(Mutex::new(initial_config)),
            state_payload: Arc::new(Mutex::new(initial_payload)),
            running: Arc::new(AtomicBool::new(true)),
            ui_visible: Arc::new(AtomicBool::new(true)),
            config_dirty: Arc::new(AtomicBool::new(false)),
            state_version: Arc::new(AtomicU64::new(1)),
            wake: Arc::new(WakeSignal::new()),
            thread_handle: Mutex::new(None),
        }
    }

    /// Wake the engine thread immediately after a config change (and optionally mark dirty for disk save).
    pub fn notify_config_changed(&self, persist: bool) {
        if persist {
            self.config_dirty.store(true, Ordering::Release);
        }
        self.wake.notify();
    }

    pub fn take_config_dirty(&self) -> bool {
        self.config_dirty.swap(false, Ordering::AcqRel)
    }

    pub fn set_ui_visible(&self, visible: bool) {
        self.ui_visible.store(visible, Ordering::Release);
        if visible {
            self.wake.notify();
        }
    }

    pub fn is_ui_visible(&self) -> bool {
        self.ui_visible.load(Ordering::Acquire)
    }

    /// Cleanly stop the engine thread and join it before process exit.
    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
        self.wake.notify();
        if let Ok(mut slot) = self.thread_handle.lock() {
            if let Some(handle) = slot.take() {
                let _ = handle.join();
            }
        }
    }

    pub fn start(
        &self,
        audio: Arc<AudioVisualizer>,
        ble: Arc<GoveeBleManager>,
        app: tauri::AppHandle,
        flush_config: Arc<dyn Fn() + Send + Sync>,
    ) {
        let config_clone = Arc::clone(&self.config);
        let payload_clone = Arc::clone(&self.state_payload);
        let running_clone = Arc::clone(&self.running);
        let ui_visible_clone = Arc::clone(&self.ui_visible);
        let config_dirty_clone = Arc::clone(&self.config_dirty);
        let version_clone = Arc::clone(&self.state_version);
        let wake_clone = Arc::clone(&self.wake);
        let audio_clone = Arc::clone(&audio);
        let ble_clone = Arc::clone(&ble);

        let handle = std::thread::spawn(move || {
            let pacer = HighResPacer::new();
            // Lazy: zero startup cost! WMI/sysinfo only initializes if Thermal/Gaming/UI actually needs it.
            let mut sensors = HardwareSensors::new();
            let mut window_tracker = ActiveWindowTracker::new();
            let mut openrgb_client: Option<OpenRgbClient> = None;
            let mut devices_cache: Vec<DeviceInfo> = Vec::new();
            let mut tick: f64 = 0.0;
            let mut last_requested_led_count: u32 = 0;

            // Fast exponential reconnect backoff: 0 ms (immediate!) -> 50 -> 100 -> 250 -> 500 -> 1000 ms.
            let mut next_connect_at = Instant::now();
            let mut reconnect_backoff_ms: u64 = 50;
            let mut last_device_poll = Instant::now();

            // Cached sensor/window readings (refreshed at 1 Hz only when relevant).
            let mut cpu_usage = 0.0f32;
            let mut cpu_temp: Option<f32> = None;
            let mut app_color = RgbColor::new(0, 210, 255);
            let mut window_info = window_tracker.get_active_window_info();
            let mut last_sensor_poll = Instant::now() - Duration::from_secs(2);
            let mut last_window_poll = Instant::now() - Duration::from_secs(2);

            // Per-(device_id, zone_id_or_all) last-sent frames so identical frames skip TCP+USB completely.
            let mut last_sent: HashMap<(u32, i32), Vec<RgbColor>> = HashMap::new();
            let mut output_colors: Vec<RgbColor> = Vec::with_capacity(240);
            let mut scratch: Vec<RgbColor> = Vec::with_capacity(240);
            let mut warn_logged_devices: Vec<u32> = Vec::new();

            // Debounced config persistence (500 ms after last dirty mark).
            let mut dirty_since: Option<Instant> = None;

            // FPS measurement (rolling 1-second window).
            let mut fps_window_start = Instant::now();
            let mut fps_frames: u32 = 0;
            let mut actual_fps: f32 = 0.0;

            // UI preview event throttle (cap at 60 Hz even when LED engine runs at 120 FPS).
            let mut last_ui_emit = Instant::now() - Duration::from_millis(20);

            let mut snake_pos: f32 = 0.0;
            let mut marquee_scroll: f32 = 0.0;
            let mut cached_marquee_key: (String, usize) = (String::new(), 0);
            let mut cached_marquee_rows: Vec<u8> = Vec::new();

            let default_layout = PanelLayout::default();
            let mut games = crate::games::Games::new(
                default_layout.lanes.max(1) as usize,
                default_layout.leds_per_lane.max(1) as usize,
            );
            let mut peaks: Vec<f32> = vec![0.0; 16];
            let mut audio_bands: Vec<f32> = vec![0.0; NUM_BANDS];

            let mut frame_started = Instant::now();
            let mut next_deadline = Instant::now();

            while running_clone.load(Ordering::Relaxed) {
                let now = Instant::now();
                let elapsed = frame_started.elapsed().as_secs_f32().clamp(0.0005, 0.25);
                frame_started = now;

                // Snapshot config + check sleep timer & ping deadlines.
                let (
                    mut mode,
                    brightness,
                    static_color,
                    led_count,
                    speed,
                    debug,
                    mut debug_index,
                    debug_paused,
                    debug_jump,
                    layout,
                    viz_style,
                    marquee_text,
                    marquee_speed,
                    game_speed,
                    target_fps,
                    target_zone,
                    sleep_remaining_secs,
                    ping_active,
                ) = {
                    let mut cfg = config_clone.lock().unwrap();

                    // Check Rust-managed sleep timer expiration.
                    let mut remaining_secs = None;
                    if let Some(deadline) = cfg.sleep_timer_until {
                        if now >= deadline {
                            cfg.sleep_timer_until = None;
                            cfg.mode = AppMode::Off;
                            config_dirty_clone.store(true, Ordering::Release);
                            log::info!("Sleep timer expired: lighting turned off");
                        } else {
                            remaining_secs =
                                Some(deadline.saturating_duration_since(now).as_secs() as u32);
                        }
                    }

                    // Check hardware ping expiration.
                    let ping_on = if let Some(until) = cfg.ping_until {
                        if now >= until {
                            cfg.ping_until = None;
                            false
                        } else {
                            true
                        }
                    } else {
                        false
                    };

                    (
                        cfg.mode,
                        cfg.brightness,
                        cfg.static_color,
                        cfg.led_count,
                        cfg.speed,
                        cfg.debug,
                        cfg.debug_index,
                        cfg.debug_paused,
                        cfg.debug_jump,
                        cfg.layout,
                        cfg.viz_style,
                        cfg.marquee_text.clone(),
                        cfg.marquee_speed,
                        cfg.game_speed,
                        normalize_target_fps(cfg.target_fps),
                        cfg.target_zone,
                        remaining_secs,
                        ping_on,
                    )
                };

                // Flush debounced settings.json writes 500 ms after last edit.
                if config_dirty_clone.load(Ordering::Acquire) {
                    let started = *dirty_since.get_or_insert(now);
                    if started.elapsed() >= Duration::from_millis(500) {
                        if config_dirty_clone.swap(false, Ordering::AcqRel) {
                            flush_config();
                        }
                        dirty_since = None;
                    }
                } else {
                    dirty_since = None;
                }

                // Advance animation clock in f64 wrapped to avoid float drift over multi-day uptime.
                tick = (tick + (elapsed as f64) * (0.05 / 0.033)) % (std::f64::consts::TAU * 1000.0);

                // Snake diagnostic head position.
                if debug == DebugPattern::Snake {
                    if debug_jump {
                        snake_pos = debug_index as f32;
                        if let Ok(mut cfg) = config_clone.lock() {
                            cfg.debug_jump = false;
                        }
                    } else if !debug_paused {
                        snake_pos += SNAKE_LEDS_PER_SEC * elapsed;
                        let span = led_count.max(1) as f32;
                        if snake_pos >= span {
                            snake_pos %= span;
                        }
                        debug_index = snake_pos as u32;
                    }
                } else {
                    snake_pos = debug_index as f32;
                }

                if mode == AppMode::Text {
                    marquee_scroll += marquee_speed * elapsed;
                    if marquee_scroll > 1_000_000.0 {
                        marquee_scroll %= 10_000.0;
                    }
                }

                // Keep game boards synchronized with panel layout & speed.
                games.sync_shape(
                    layout.lanes.max(1) as usize,
                    layout.leds_per_lane.max(1) as usize,
                );
                games.set_speed(game_speed);
                match mode {
                    AppMode::Snake => games.snake.step(elapsed),
                    AppMode::Tetris => games.tetris.step(elapsed),
                    _ => {}
                }

                // 1. Ensure OpenRGB connection (immediate attempt on frame 0 + fast backoff).
                if openrgb_client.is_none() {
                    if now >= next_connect_at {
                        match OpenRgbClient::connect("127.0.0.1", ORGB_DEFAULT_PORT) {
                            Ok(mut client) => {
                                let devs = initialize_devices(&mut client, led_count, false);
                                log::info!(
                                    "Connected to OpenRGB! Found {} controllers",
                                    devs.len()
                                );
                                devices_cache = devs;
                                openrgb_client = Some(client);
                                last_sent.clear();
                                warn_logged_devices.clear();
                                last_requested_led_count = led_count;
                                reconnect_backoff_ms = 50;
                                last_device_poll = now;
                            }
                            Err(_) => {
                                next_connect_at =
                                    now + Duration::from_millis(reconnect_backoff_ms);
                                reconnect_backoff_ms = (reconnect_backoff_ms * 2).min(1000);
                            }
                        }
                    }
                } else if let Some(ref mut client) = openrgb_client {
                    // Check for unsolicited DEVICE_LIST_UPDATED broadcasts (zero-overhead nonblocking peek).
                    let mut needs_refresh = match client.take_device_list_updated() {
                        Ok(dirty) => dirty,
                        Err(e) => {
                            log::warn!("OpenRGB socket check error: {}", e);
                            openrgb_client = None;
                            devices_cache.clear();
                            last_sent.clear();
                            next_connect_at = now + Duration::from_millis(100);
                            false
                        }
                    };

                    if let Some(ref mut client) = openrgb_client {
                        if led_count != last_requested_led_count {
                            if last_requested_led_count != 0 {
                                log::info!(
                                    "LED count changed to {}, resizing zones...",
                                    led_count
                                );
                                devices_cache = initialize_devices(client, led_count, true);
                                last_sent.clear();
                                warn_logged_devices.clear();
                            }
                            last_requested_led_count = led_count;
                        } else if needs_refresh
                            || (devices_cache.is_empty()
                                && last_device_poll.elapsed() >= Duration::from_millis(500))
                            || last_device_poll.elapsed() >= Duration::from_secs(5)
                        {
                            last_device_poll = now;
                            if needs_refresh {
                                let devs = initialize_devices(client, led_count, false);
                                log::info!(
                                    "OpenRGB hot-plug refresh: {} controllers active",
                                    devs.len()
                                );
                                devices_cache = devs;
                                last_sent.clear();
                                warn_logged_devices.clear();
                                needs_refresh = false;
                            } else {
                                match client.get_controller_count() {
                                    Ok(count) => {
                                        if devices_cache.len() != count as usize {
                                            devices_cache = if count == 0 {
                                                Vec::new()
                                            } else {
                                                initialize_devices(client, led_count, false)
                                            };
                                            last_sent.clear();
                                            warn_logged_devices.clear();
                                        }
                                    }
                                    Err(e) => {
                                        log::warn!("OpenRGB keepalive failed: {}", e);
                                        openrgb_client = None;
                                        devices_cache.clear();
                                        last_sent.clear();
                                        next_connect_at = now + Duration::from_millis(100);
                                    }
                                }
                            }
                            let _ = needs_refresh;
                        }
                    }
                }

                // 2. Poll foreground window (1 Hz when needed or UI visible) and CPU/thermal sensors (only when needed!).
                let ui_visible = ui_visible_clone.load(Ordering::Acquire);
                let needs_window =
                    ui_visible || matches!(mode, AppMode::Smart | AppMode::AppSync);
                if needs_window && last_window_poll.elapsed() >= Duration::from_secs(1) {
                    last_window_poll = now;
                    window_info = window_tracker.get_active_window_info();
                    app_color = extract_app_color(&window_info.process_name, &window_info.title);
                }

                let needs_sensors =
                    ui_visible || matches!(mode, AppMode::Thermal | AppMode::Gaming | AppMode::Smart);
                if needs_sensors && last_sensor_poll.elapsed() >= Duration::from_secs(1) {
                    last_sensor_poll = now;
                    let (usage, temp) = sensors.get_metrics();
                    cpu_usage = usage;
                    cpu_temp = temp;
                }

                // 3. Manage audio capture (only when Visualizer or idle Smart mode needs it).
                let smart_context_override = mode == AppMode::Smart
                    && (window_info.is_coding
                        || window_info.is_gaming
                        || cpu_temp.is_some_and(|t| t > 72.0));
                let needs_audio = debug == DebugPattern::Off
                    && !ping_active
                    && (mode == AppMode::Visualizer
                        || (mode == AppMode::Smart && !smart_context_override));

                audio_clone.set_target_fps(target_fps);
                audio_clone.set_needed(needs_audio);
                if needs_audio {
                    audio_clone.read_bands_into(&mut audio_bands);
                } else if audio_bands.iter().any(|&v| v != 0.0) {
                    audio_bands.fill(0.0);
                }

                // Resolve Smart mode into its active rendering mode (fixing the dead-code audio branch!).
                let peak_audio = audio_bands.iter().copied().fold(0.0f32, f32::max);
                let effective_mode = match mode {
                    AppMode::Smart => {
                        if window_info.is_coding {
                            AppMode::Coding
                        } else if window_info.is_gaming || cpu_temp.is_some_and(|t| t > 72.0) {
                            AppMode::Gaming
                        } else if peak_audio > 0.08 {
                            AppMode::Visualizer
                        } else {
                            AppMode::Breathing
                        }
                    }
                    other => other,
                };

                // Emit live preview events ONLY when UI window is visible, capped at <= 60 Hz.
                if ui_visible && last_ui_emit.elapsed() >= Duration::from_millis(16) {
                    let mut emitted = false;
                    if needs_audio {
                        let _ = app.emit("audio-bands", &audio_bands);
                        emitted = true;
                    }
                    let game_kind = match mode {
                        AppMode::Snake => Some(crate::games::GameKind::Snake),
                        AppMode::Tetris => Some(crate::games::GameKind::Tetris),
                        _ => None,
                    };
                    if let Some(kind) = game_kind {
                        let snapshot = games.snapshot(kind);
                        let _ = app.emit("game-frame", &snapshot);
                        emitted = true;
                    }
                    if emitted {
                        last_ui_emit = now;
                    }
                }

                // Keep compiled marquee bitmap cached so Text mode doesn't rebuild it 60-120x/sec.
                if effective_mode == AppMode::Text {
                    let rows = layout.leds_per_lane.max(1) as usize;
                    if cached_marquee_key.0 != marquee_text || cached_marquee_key.1 != rows {
                        build_marquee_template(&marquee_text, rows, &mut cached_marquee_rows);
                        cached_marquee_key = (marquee_text.clone(), rows);
                    }
                }

                // 4. Generate LED frame into reusable `output_colors`.
                let render_ctx = RenderContext {
                    mode: effective_mode,
                    led_count,
                    brightness,
                    static_color,
                    app_color,
                    cpu_temp,
                    tick: (tick as f32) * speed,
                    dt: elapsed,
                    audio_bands: &audio_bands,
                    layout: &layout,
                    viz_style,
                    marquee_template: &cached_marquee_rows,
                    marquee_scroll,
                };
                let current_rgb = generate_frame(
                    &render_ctx,
                    &mut peaks,
                    &mut games,
                    &mut output_colors,
                );

                // Mirror dominant color to Govee BLE strip (non-blocking, rate-limited in BLE worker).
                let ble_color = if ping_active {
                    RgbColor::new(255, 255, 255)
                } else {
                    current_rgb
                };
                ble_clone.set_target(ble_color, mode == AppMode::Off && !ping_active, brightness);

                // 5. Transmit to OpenRGB hardware using zone-targeted updates where possible.
                let is_connected = openrgb_client.is_some();
                if let Some(ref mut client) = openrgb_client {
                    let mut failed = false;
                    for dev in &devices_cache {
                        let dev_led_count = if dev.led_count > 0 {
                            dev.led_count
                        } else {
                            led_count
                        };

                        if ping_active {
                            scratch.clear();
                            scratch.resize(dev_led_count as usize, RgbColor::new(255, 255, 255));
                            if send_if_changed(client, dev.id, -1, &scratch, &mut last_sent).is_err()
                            {
                                failed = true;
                                break;
                            }
                            continue;
                        }

                        if debug != DebugPattern::Off {
                            // If targeting a single zone that this device actually exposes, run the
                            // diagnostic on that zone's 0-based indices; otherwise run across the entire controller.
                            if let Some(tz) = effective_target_zone(dev, target_zone) {
                                if let Some(zone) = dev.zones.iter().find(|z| z.id == tz && z.leds_count > 0) {
                                    fill_debug_frame(
                                        debug,
                                        debug_index,
                                        snake_pos,
                                        zone.leds_count as usize,
                                        &mut scratch,
                                    );
                                    if send_if_changed(
                                        client,
                                        dev.id,
                                        zone.id as i32,
                                        &scratch,
                                        &mut last_sent,
                                    )
                                    .is_err()
                                    {
                                        failed = true;
                                        break;
                                    }
                                    continue;
                                }
                            }

                            fill_debug_frame(
                                debug,
                                debug_index,
                                snake_pos,
                                dev_led_count as usize,
                                &mut scratch,
                            );
                            if send_if_changed(client, dev.id, -1, &scratch, &mut last_sent).is_err()
                            {
                                failed = true;
                                break;
                            }
                            continue;
                        }

                        // Normal mode: use zone-targeted `UpdateZoneLEDs` when the device exposes zones!
                        // On ASUS PRIME B760M-A (Zone 0 = 1 SMD LED, Zones 1-3 = 39-LED ARGB headers):
                        // - Targeting Zone 1 sends ONLY 2 USB HID packets/frame instead of 7-19!
                        // - On single-zone or other controllers that do not expose the selected zone,
                        //   `effective_target_zone` falls back to `None` so they are never forced dark.
                        let dev_target_zone = effective_target_zone(dev, target_zone);
                        if !dev.zones.is_empty() {
                            for zone in &dev.zones {
                                if zone.leds_count == 0 {
                                    continue;
                                }
                                let is_smd_zone = zone.id == 0 && zone.leds_count == 1 && dev.zones.len() > 1;
                                scratch.clear();

                                if mode == AppMode::Off {
                                    scratch.resize(zone.leds_count as usize, RgbColor::BLACK);
                                } else if is_smd_zone {
                                    // Motherboard SMD LED mirrors dominant color when all zones or zone 0 is active.
                                    let smd_color = if dev_target_zone.is_none() || dev_target_zone == Some(0) {
                                        current_rgb
                                    } else {
                                        RgbColor::BLACK
                                    };
                                    scratch.push(smd_color);
                                } else if dev_target_zone.is_some() && dev_target_zone != Some(zone.id) {
                                    // Non-targeted addressable header: ensure it stays dark (sent once, then skipped by diff cache!).
                                    scratch.resize(zone.leds_count as usize, RgbColor::BLACK);
                                } else {
                                    // Active addressable header: map 0-based strip indices directly into this zone.
                                    if zone.leds_count > led_count && !warn_logged_devices.contains(&dev.id) {
                                        log::warn!(
                                            "Device {} zone {} reports {} LEDs but grid covers {}; trailing LEDs stay dark.",
                                            dev.id,
                                            zone.id,
                                            zone.leds_count,
                                            led_count
                                        );
                                        warn_logged_devices.push(dev.id);
                                    }
                                    let n = zone.leds_count as usize;
                                    let copy_len = n.min(output_colors.len());
                                    scratch.extend_from_slice(&output_colors[..copy_len]);
                                    if copy_len < n {
                                        scratch.resize(n, RgbColor::BLACK);
                                    }
                                }

                                if send_if_changed(
                                    client,
                                    dev.id,
                                    zone.id as i32,
                                    &scratch,
                                    &mut last_sent,
                                )
                                .is_err()
                                {
                                    failed = true;
                                    break;
                                }
                            }
                            if failed {
                                break;
                            }
                        } else {
                            // Single-strip fallback device with no zone metadata.
                            scratch.clear();
                            if mode == AppMode::Off {
                                scratch.resize(dev_led_count as usize, RgbColor::BLACK);
                            } else {
                                let n = dev_led_count as usize;
                                let copy_len = n.min(output_colors.len());
                                scratch.extend_from_slice(&output_colors[..copy_len]);
                                if copy_len < n {
                                    scratch.resize(n, RgbColor::BLACK);
                                }
                            }
                            if send_if_changed(client, dev.id, -1, &scratch, &mut last_sent).is_err()
                            {
                                failed = true;
                                break;
                            }
                        }
                    }

                    if failed {
                        log::warn!("OpenRGB connection lost, resetting client");
                        openrgb_client = None;
                        devices_cache.clear();
                        last_sent.clear();
                        next_connect_at = now + Duration::from_millis(100);
                    }
                }

                // Update live measured FPS counter once per second.
                fps_frames += 1;
                let fps_dt = fps_window_start.elapsed().as_secs_f32();
                if fps_dt >= 1.0 {
                    actual_fps = fps_frames as f32 / fps_dt;
                    fps_frames = 0;
                    fps_window_start = now;
                }

                // 6. Update shared UI state payload & bump monotonic state_version on any real change.
                if let Ok(mut payload) = payload_clone.lock() {
                    let new_app = if window_info.process_name.is_empty() {
                        "Desktop"
                    } else {
                        window_info.process_name.as_str()
                    };
                    let devices_changed = payload.devices != devices_cache;
                    let sensitivity = audio_clone.get_sensitivity();
                    let rounded_fps = (actual_fps * 10.0).round() / 10.0;
                    let ble_snap = ble_clone.snapshot();
                    let ble_changed = payload.ble_connected != ble_snap.connected
                        || payload.ble_scanning != ble_snap.scanning
                        || payload.ble_device_address != ble_snap.device_address
                        || payload.ble_device_name != ble_snap.device_name
                        || payload.ble_status != ble_snap.status
                        || payload.ble_discovered != ble_snap.discovered;

                    let changed = payload.connected != is_connected
                        || payload.active_mode != mode
                        || (payload.brightness - brightness).abs() > 1e-4
                        || payload.static_color != static_color
                        || payload.current_color != current_rgb
                        || (payload.cpu_usage - cpu_usage).abs() > 0.2
                        || payload.cpu_temp != cpu_temp
                        || payload.active_app != new_app
                        || payload.is_coding_detected != window_info.is_coding
                        || payload.is_gaming_detected != window_info.is_gaming
                        || devices_changed
                        || payload.led_count != led_count
                        || (payload.audio_sensitivity - sensitivity).abs() > 1e-3
                        || payload.app_color != app_color
                        || payload.debug != debug
                        || payload.debug_index != debug_index
                        || payload.debug_paused != debug_paused
                        || payload.layout != layout
                        || payload.viz_style != viz_style
                        || payload.marquee_text != marquee_text
                        || (payload.marquee_speed - marquee_speed).abs() > 1e-3
                        || (payload.game_speed - game_speed).abs() > 1e-3
                        || payload.target_fps != target_fps
                        || (payload.actual_fps - rounded_fps).abs() >= 0.5
                        || payload.target_zone != target_zone
                        || payload.sleep_timer_remaining_secs != sleep_remaining_secs
                        || ble_changed;

                    if changed {
                        let ver = version_clone.fetch_add(1, Ordering::Relaxed) + 1;
                        payload.state_version = ver;
                        payload.connected = is_connected;
                        payload.active_mode = mode;
                        payload.brightness = brightness;
                        payload.static_color = static_color;
                        payload.current_color = current_rgb;
                        payload.cpu_usage = cpu_usage;
                        payload.cpu_temp = cpu_temp;
                        if payload.active_app != new_app {
                            payload.active_app.clear();
                            payload.active_app.push_str(new_app);
                        }
                        payload.is_coding_detected = window_info.is_coding;
                        payload.is_gaming_detected = window_info.is_gaming;
                        if devices_changed {
                            payload.devices = devices_cache.clone();
                        }
                        payload.led_count = led_count;
                        payload.audio_sensitivity = sensitivity;
                        payload.app_color = app_color;
                        payload.debug = debug;
                        payload.debug_index = debug_index;
                        payload.debug_paused = debug_paused;
                        payload.layout = layout;
                        payload.viz_style = viz_style;
                        if payload.marquee_text != marquee_text {
                            payload.marquee_text = marquee_text;
                        }
                        payload.marquee_speed = marquee_speed;
                        payload.game_speed = game_speed;
                        payload.target_fps = target_fps;
                        payload.actual_fps = rounded_fps;
                        payload.target_zone = target_zone;
                        payload.sleep_timer_remaining_secs = sleep_remaining_secs;
                        if ble_changed {
                            payload.ble_connected = ble_snap.connected;
                            payload.ble_scanning = ble_snap.scanning;
                            payload.ble_device_address = ble_snap.device_address;
                            payload.ble_device_name = ble_snap.device_name;
                            payload.ble_status = ble_snap.status;
                            payload.ble_discovered = ble_snap.discovered;
                        }
                    }
                    // Keep audio_bands up to date for initial `get_state` hydration.
                    if payload.audio_bands.len() != audio_bands.len() {
                        payload.audio_bands = audio_bands.clone();
                    } else {
                        payload.audio_bands.copy_from_slice(&audio_bands);
                    }
                }

                // 7. Deadline-paced sleep with instant wakeup on user edits / shutdown.
                let is_static_idle = debug == DebugPattern::Off
                    && !ping_active
                    && matches!(effective_mode, AppMode::Off | AppMode::Static | AppMode::Coding)
                    && mode != AppMode::Smart
                    && openrgb_client.is_some();

                let frame_period = if is_static_idle {
                    Duration::from_millis(500)
                } else if openrgb_client.is_none() && !ui_visible {
                    Duration::from_millis(reconnect_backoff_ms.min(250))
                } else {
                    Duration::from_secs_f64(1.0 / (target_fps as f64))
                };

                let after_work = Instant::now();
                if is_static_idle || next_deadline + frame_period < after_work {
                    next_deadline = after_work + frame_period;
                } else {
                    next_deadline += frame_period;
                }

                // Ensure debounced config flush doesn't wait longer than 500 ms.
                let mut wait_dur = next_deadline.saturating_duration_since(after_work);
                if let Some(d_since) = dirty_since {
                    let flush_rem = Duration::from_millis(500).saturating_sub(d_since.elapsed());
                    if flush_rem < wait_dur {
                        wait_dur = flush_rem;
                    }
                }

                // Also ensure ping expiration wakes promptly even in Static/Off modes.
                if ping_active && wait_dur > Duration::from_millis(50) {
                    wait_dur = Duration::from_millis(50);
                }

                pacer.wait(wait_dur, &wake_clone);

                // Suppress unused-mut lint cleanly on mode
                let _ = &mut mode;
            }

            // Flush any pending config changes and stop audio before thread exit.
            if config_dirty_clone.swap(false, Ordering::AcqRel) {
                flush_config();
            }
            audio_clone.stop();
        });

        if let Ok(mut slot) = self.thread_handle.lock() {
            *slot = Some(handle);
        }
    }
}

/// Resolve the effective zone target for a specific device.
///
/// If the requested `target_zone` exists and has LEDs on `dev`, preserve it
/// (keeping the 2-HID-packet fast path on multi-header motherboards).
/// Otherwise fall back to `None` (all populated zones) so single-zone or
/// non-ASUS controllers are never silently blacked out.
pub fn effective_target_zone(dev: &DeviceInfo, target_zone: Option<u32>) -> Option<u32> {
    match target_zone {
        Some(tz) if dev.zones.iter().any(|z| z.id == tz && z.leds_count > 0) => Some(tz),
        _ => None,
    }
}

/// Send an LED buffer to OpenRGB only if it differs from the last sent buffer for `(dev_id, zone_key)`.
/// `zone_key == -1` uses `update_leds`; `zone_key >= 0` uses `update_zone_leds`.
fn send_if_changed(
    client: &mut OpenRgbClient,
    dev_id: u32,
    zone_key: i32,
    colors: &[RgbColor],
    last_sent: &mut HashMap<(u32, i32), Vec<RgbColor>>,
) -> Result<(), String> {
    if let Some(prev) = last_sent.get(&(dev_id, zone_key)) {
        if prev.as_slice() == colors {
            return Ok(());
        }
    }

    if zone_key < 0 {
        client.update_leds(dev_id, colors)?;
    } else {
        client.update_zone_leds(dev_id, zone_key as u32, colors)?;
    }

    last_sent
        .entry((dev_id, zone_key))
        .and_modify(|prev| prev.clone_from_slice_or_resize(colors))
        .or_insert_with(|| colors.to_vec());
    Ok(())
}

trait VecCloneHelper {
    fn clone_from_slice_or_resize(&mut self, src: &[RgbColor]);
}

impl VecCloneHelper for Vec<RgbColor> {
    fn clone_from_slice_or_resize(&mut self, src: &[RgbColor]) {
        self.clear();
        self.extend_from_slice(src);
    }
}

fn initialize_devices(client: &mut OpenRgbClient, led_count: u32, resize: bool) -> Vec<DeviceInfo> {
    let count = client.get_controller_count().unwrap_or(0);
    let mut devs = Vec::with_capacity(count as usize);
    for i in 0..count {
        if let Ok(mut info) = client.get_controller_data(i) {
            client.set_custom_mode(i).ok();

            for z in &info.zones {
                log::info!(
                    "Device {} '{}' zone {} '{}': {} LEDs (range {}..{})",
                    i,
                    info.name,
                    z.id,
                    z.name,
                    z.leds_count,
                    z.leds_min,
                    z.leds_max
                );
            }

            let mut resized = false;
            if resize {
                for zone in &info.zones {
                    if zone.leds_count > 0 && zone.leds_count != led_count {
                        let within_range = zone.leds_max == 0
                            || (led_count >= zone.leds_min && led_count <= zone.leds_max);
                        if within_range {
                            client.resize_zone(i, zone.id, led_count).ok();
                            resized = true;
                        }
                    }
                }
            }
            if resized {
                if let Ok(updated_info) = client.get_controller_data(i) {
                    info = updated_info;
                }
            }
            devs.push(info);
        }
    }
    devs
}

fn temp_to_color(temp: f32) -> RgbColor {
    let t = temp.clamp(35.0, 85.0);
    if t < 50.0 {
        let ratio = (t - 35.0) / 15.0;
        let g = (220.0 + 35.0 * ratio) as u8;
        let b = (255.0 * (1.0 - ratio) + 100.0 * ratio) as u8;
        RgbColor::new(0, g, b)
    } else if t < 68.0 {
        let ratio = (t - 50.0) / 18.0;
        let r = (255.0 * ratio) as u8;
        let g = (255.0 - 65.0 * ratio) as u8;
        let b = (100.0 * (1.0 - ratio)) as u8;
        RgbColor::new(r, g, b)
    } else {
        let ratio = ((t - 68.0) / 17.0).min(1.0);
        let g = (190.0 * (1.0 - ratio) + 10.0 * ratio) as u8;
        let b = (20.0 * ratio) as u8;
        RgbColor::new(255, g, b)
    }
}

const SNAKE_LEDS_PER_SEC: f32 = 12.0;
const PEAK_DECAY_PER_SEC: f32 = 0.55;
const LED_DEADZONE: f32 = 6.0;

pub fn probe_color(i: usize) -> RgbColor {
    match i % 40 {
        0..=9 => RgbColor::new(255, 0, 0),
        10..=19 => RgbColor::new(0, 255, 0),
        20..=29 => RgbColor::new(0, 0, 255),
        _ => RgbColor::new(255, 255, 255),
    }
}

pub fn fill_debug_frame(
    pattern: DebugPattern,
    index: u32,
    head: f32,
    count: usize,
    out: &mut Vec<RgbColor>,
) {
    const DIM: RgbColor = RgbColor::BLACK;
    let white = RgbColor::new(255, 255, 255);
    let red = RgbColor::new(255, 0, 0);
    let blue = RgbColor::new(0, 0, 255);
    let n = count.max(1);

    out.clear();
    out.reserve(count);

    match pattern {
        DebugPattern::Off => {}
        DebugPattern::AllWhite => out.resize(count, white),
        DebugPattern::Count => {
            for i in 0..count {
                out.push(probe_color(i));
            }
        }
        DebugPattern::Snake => {
            let tail = (count as f32 / 6.0).clamp(3.0, 10.0);
            let head_pos = head.rem_euclid(n as f32);

            for i in 0..count {
                let behind = (head_pos - i as f32).rem_euclid(n as f32);
                let pulse = if behind < tail {
                    1.0 - behind / tail
                } else {
                    0.0
                };
                let ruler = if i % 10 == 0 { 0.12 } else { 0.0 };

                if pulse > 0.01 {
                    let l = pulse;
                    out.push(RgbColor::new(
                        (255.0 * l * l * l) as u8,
                        (255.0 * l * l) as u8,
                        (255.0 * l) as u8,
                    ));
                } else {
                    let g = (ruler * 255.0) as u8;
                    out.push(RgbColor::new(g, g, g));
                }
            }
        }
        DebugPattern::Single => {
            let target = (index as usize).min(count.saturating_sub(1));
            out.resize(count, DIM);
            if let Some(slot) = out.get_mut(target) {
                *slot = white;
            }
        }
        DebugPattern::Tens => {
            for i in 0..count {
                if i % 10 == 0 {
                    out.push(white);
                } else if i % 5 == 0 {
                    out.push(RgbColor::new(40, 40, 40));
                } else {
                    out.push(DIM);
                }
            }
        }
        DebugPattern::Halves => {
            let mid = count / 2;
            for i in 0..count {
                out.push(if i < mid { red } else { blue });
            }
        }
    }
}

/// Precompile marquee text into bottom-up lane-ordered row bitmasks once whenever
/// text or panel height changes.
pub fn build_marquee_template(text: &str, panel_rows: usize, out: &mut Vec<u8>) {
    out.clear();
    for ch in text.chars() {
        out.extend(font::glyph_rows_bottom_up(ch));
        out.resize(out.len() + font::GLYPH_GAP, 0);
    }
    if !out.is_empty() {
        out.resize(out.len() + panel_rows.max(1), 0);
    }
}

pub fn render_marquee_into(
    template: &[u8],
    scroll: f32,
    layout: &PanelLayout,
    led_count: u32,
    color: RgbColor,
    brightness: f32,
    out: &mut Vec<RgbColor>,
) {
    if template.is_empty() {
        render_grid_into(layout, led_count, out, |_r, _c| RgbColor::BLACK);
        return;
    }

    let period = template.len();
    let offset = (scroll.floor() as isize).rem_euclid(period as isize) as usize;
    let lit = apply_brightness(color, brightness);

    render_grid_into(layout, led_count, out, |row, col| {
        let glyph_row = template[(row as usize + offset) % period];
        if (glyph_row >> col) & 1 == 1 {
            lit
        } else {
            RgbColor::BLACK
        }
    });
}

fn apply_brightness(color: RgbColor, brightness: f32) -> RgbColor {
    let b = brightness.clamp(0.0, 1.0);
    if color.r.max(color.g).max(color.b) as f32 * b < LED_DEADZONE {
        return RgbColor::BLACK;
    }
    RgbColor::new(
        (color.r as f32 * b) as u8,
        (color.g as f32 * b) as u8,
        (color.b as f32 * b) as u8,
    )
}

fn spectrum_color(t: f32) -> RgbColor {
    let hue = 340.0 - t.clamp(0.0, 1.0) * 180.0;
    hsl_to_rgb(hue, 1.0, 0.5)
}

fn mix_white(color: RgbColor, amount: f32) -> RgbColor {
    let a = amount.clamp(0.0, 1.0);
    let f = |c: u8| (c as f32 + (255.0 - c as f32) * a) as u8;
    RgbColor::new(f(color.r), f(color.g), f(color.b))
}

struct RenderContext<'a> {
    mode: AppMode,
    led_count: u32,
    brightness: f32,
    static_color: RgbColor,
    app_color: RgbColor,
    cpu_temp: Option<f32>,
    tick: f32,
    dt: f32,
    audio_bands: &'a [f32],
    layout: &'a PanelLayout,
    viz_style: VizStyle,
    marquee_template: &'a [u8],
    marquee_scroll: f32,
}

fn generate_frame(
    ctx: &RenderContext<'_>,
    peaks: &mut Vec<f32>,
    games: &mut crate::games::Games,
    out: &mut Vec<RgbColor>,
) -> RgbColor {
    let rows = ctx.layout.leds_per_lane.max(1);
    let cols = ctx.layout.lanes.max(1);

    let render_game = |board: &dyn crate::games::Board, out: &mut Vec<RgbColor>| {
        let (lanes, board_rows) = board.dims();
        render_grid_into(ctx.layout, ctx.led_count, out, |row, col| {
            let (r, c) = (row as usize, col as usize);
            if r >= board_rows || c >= lanes {
                return RgbColor::BLACK;
            }
            match board.cell(r, c) {
                Some(i) => apply_brightness(
                    crate::games::game_color(i, ctx.static_color),
                    ctx.brightness,
                ),
                None => RgbColor::BLACK,
            }
        });
    };

    match ctx.mode {
        AppMode::AppSync => {
            let base_color = apply_brightness(ctx.app_color, ctx.brightness);
            render_grid_into(ctx.layout, ctx.led_count, out, |row, _col| {
                let t = row as f32 / rows as f32;
                let wave = 0.82 + 0.18 * (t * TAU + ctx.tick * 2.0).sin();
                apply_brightness(base_color, wave)
            });
            base_color
        }
        AppMode::Coding => {
            let base_color = RgbColor::new(10, 140, 240);
            let c = apply_brightness(base_color, (ctx.brightness * 0.35).min(0.35));
            render_grid_into(ctx.layout, ctx.led_count, out, |_r, _c| c);
            c
        }
        AppMode::Gaming | AppMode::Thermal => {
            let Some(cpu_temp) = ctx.cpu_temp else {
                render_grid_into(ctx.layout, ctx.led_count, out, |_r, _c| RgbColor::BLACK);
                return RgbColor::BLACK;
            };

            let temp_color = temp_to_color(cpu_temp);
            let pulse = 0.85 + 0.15 * (ctx.tick * 4.0).sin();
            let fill = ((cpu_temp.clamp(35.0, 85.0) - 35.0) / 50.0) * rows as f32;
            let lit = apply_brightness(temp_color, ctx.brightness * pulse);
            let head = apply_brightness(mix_white(temp_color, 0.6), ctx.brightness * 0.55);

            let tip = fill.floor() as u32;
            let frac = fill - tip as f32;

            render_grid_into(ctx.layout, ctx.led_count, out, |row, _col| {
                if row < tip {
                    lit
                } else if row == tip {
                    apply_brightness(head, frac.max(0.25))
                } else {
                    RgbColor::BLACK
                }
            });
            lit
        }
        AppMode::Breathing | AppMode::Smart => {
            let breath = (ctx.tick.sin() + 1.0) * 0.5;
            let c = apply_brightness(ctx.static_color, ctx.brightness * (0.15 + 0.85 * breath));
            render_grid_into(ctx.layout, ctx.led_count, out, |_r, _c| c);
            c
        }
        AppMode::Rainbow => {
            render_grid_into(ctx.layout, ctx.led_count, out, |row, _col| {
                let hue = ((row as f32 / rows as f32) * 360.0 + ctx.tick * 60.0).rem_euclid(360.0);
                apply_brightness(hsl_to_rgb(hue, 1.0, 0.5), ctx.brightness)
            });
            apply_brightness(
                hsl_to_rgb((ctx.tick * 60.0).rem_euclid(360.0), 1.0, 0.5),
                ctx.brightness,
            )
        }
        AppMode::Static => {
            let c = apply_brightness(ctx.static_color, ctx.brightness);
            render_grid_into(ctx.layout, ctx.led_count, out, |_r, _c| c);
            c
        }
        AppMode::Text => {
            render_marquee_into(
                ctx.marquee_template,
                ctx.marquee_scroll,
                ctx.layout,
                ctx.led_count,
                ctx.static_color,
                ctx.brightness,
                out,
            );
            apply_brightness(ctx.static_color, ctx.brightness)
        }
        AppMode::Snake => {
            render_game(&games.snake, out);
            apply_brightness(mix_white(ctx.static_color, 0.75), ctx.brightness)
        }
        AppMode::Tetris => {
            render_game(&games.tetris, out);
            apply_brightness(ctx.static_color, ctx.brightness)
        }
        AppMode::Off => {
            render_grid_into(ctx.layout, ctx.led_count, out, |_r, _c| RgbColor::BLACK);
            RgbColor::BLACK
        }
        AppMode::Visualizer => {
            let bands_len = ctx.audio_bands.len();
            // Gate on the PEAK band rather than mean across 24 bands so pure
            // kick drums / sub-bass notes don't get blanked as silence.
            let peak_band = ctx.audio_bands.iter().copied().fold(0.0f32, f32::max);

            if bands_len == 0 || peak_band < 0.02 {
                peaks.fill(0.0);
                render_grid_into(ctx.layout, ctx.led_count, out, |_r, _c| RgbColor::BLACK);
                return RgbColor::BLACK;
            }

            let mut levels = [0.0f32; 16];
            let active_cols = (cols as usize).min(levels.len());
            for (c, lvl) in levels.iter_mut().take(active_cols).enumerate() {
                let start = c * bands_len / active_cols;
                let end = (((c + 1) * bands_len / active_cols).max(start + 1)).min(bands_len);
                *lvl = ctx.audio_bands[start..end]
                    .iter()
                    .copied()
                    .fold(0.0f32, f32::max);
            }

            // Time-independent peak-hold decay using actual frame `dt`.
            let decay = PEAK_DECAY_PER_SEC * ctx.dt;
            if peaks.len() < active_cols {
                peaks.resize(active_cols, 0.0);
            }
            for i in 0..active_cols {
                let lvl = levels[i];
                peaks[i] = if lvl >= peaks[i] {
                    lvl
                } else {
                    (peaks[i] - decay).max(lvl)
                };
            }

            let dominant = apply_brightness(
                spectrum_color(0.0),
                (ctx.brightness * (0.4 + 0.6 * levels[0])).clamp(0.0, 1.0),
            );

            match ctx.viz_style {
                VizStyle::Columns => render_grid_into(ctx.layout, ctx.led_count, out, |row, col| {
                    let c_idx = (col as usize) % active_cols;
                    let lvl = levels[c_idx];
                    let peak = peaks[c_idx];
                    let height = lvl * rows as f32;
                    let peak_row = peak * rows as f32;

                    let t = if cols > 1 {
                        col as f32 / (cols - 1) as f32
                    } else {
                        0.0
                    };
                    let base = spectrum_color(t);

                    if (row as f32) < height - 1.0 {
                        apply_brightness(base, ctx.brightness)
                    } else if (row as f32) < height {
                        apply_brightness(mix_white(base, 0.55), ctx.brightness)
                    } else if (row as f32) <= peak_row && (row as f32) > peak_row - 1.0 {
                        apply_brightness(mix_white(base, 0.7), ctx.brightness * 0.8)
                    } else {
                        RgbColor::BLACK
                    }
                }),
                VizStyle::Rows => {
                    let mut row_levels = [0.0f32; 128];
                    let active_rows = (rows as usize).min(row_levels.len());
                    for (r, lvl) in row_levels.iter_mut().take(active_rows).enumerate() {
                        let start = r * bands_len / active_rows;
                        let end =
                            (((r + 1) * bands_len / active_rows).max(start + 1)).min(bands_len);
                        *lvl = ctx.audio_bands[start..end]
                            .iter()
                            .copied()
                            .fold(0.0f32, f32::max);
                    }
                    render_grid_into(ctx.layout, ctx.led_count, out, |row, _col| {
                        let band_row = if ctx.layout.bass_at_top {
                            rows.saturating_sub(1).saturating_sub(row)
                        } else {
                            row
                        };
                        let lvl = row_levels[(band_row as usize) % active_rows];
                        let t = band_row as f32 / rows as f32;
                        apply_brightness(spectrum_color(t), ctx.brightness * lvl.clamp(0.0, 1.0))
                    });
                }
                VizStyle::Bloom => {
                    let mid = (rows as f32 - 1.0) / 2.0;
                    render_grid_into(ctx.layout, ctx.led_count, out, |row, col| {
                        let lvl = levels[(col as usize) % active_cols];
                        let d = ((row as f32 - mid).abs() / mid.max(1.0)).clamp(0.0, 1.0);
                        let radial = 1.0 - d;
                        let v = (lvl * 1.3 - d * 0.9).clamp(0.0, 1.0);
                        let t = if cols > 1 {
                            col as f32 / (cols - 1) as f32
                        } else {
                            0.0
                        };
                        let amount = (v * (0.5 + 0.5 * radial)).clamp(0.0, 1.0);
                        apply_brightness(spectrum_color(t), ctx.brightness * amount)
                    });
                }
            }

            dominant
        }
    }
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> RgbColor {
    let h = h.rem_euclid(360.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;

    let (r_p, g_p, b_p) = match h as u32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };

    RgbColor::new(
        ((r_p + m) * 255.0) as u8,
        ((g_p + m) * 255.0) as u8,
        ((b_p + m) * 255.0) as u8,
    )
}

pub fn extract_app_color(process_name: &str, title: &str) -> RgbColor {
    let proc = process_name.to_lowercase();
    let tit = title.to_lowercase();

    if proc.contains("spotify") || tit.contains("spotify") {
        RgbColor::new(30, 215, 96)
    } else if proc.contains("discord") || tit.contains("discord") {
        RgbColor::new(88, 101, 242)
    } else if proc.contains("code")
        || proc.contains("cursor")
        || proc.contains("devenv")
        || proc.contains("visual studio")
    {
        RgbColor::new(0, 122, 204)
    } else if proc.contains("chrome") {
        RgbColor::new(66, 133, 244)
    } else if proc.contains("msedge") || proc.contains("edge") {
        RgbColor::new(0, 164, 239)
    } else if proc.contains("firefox") {
        RgbColor::new(255, 113, 57)
    } else if proc.contains("steam") {
        RgbColor::new(0, 173, 238)
    } else if proc.contains("photoshop") {
        RgbColor::new(49, 168, 255)
    } else if proc.contains("illustrator") {
        RgbColor::new(255, 154, 0)
    } else if proc.contains("premiere") {
        RgbColor::new(153, 153, 255)
    } else if proc.contains("figma") {
        RgbColor::new(242, 78, 30)
    } else if proc.contains("slack") {
        RgbColor::new(224, 30, 90)
    } else if proc.contains("obs64") || proc.contains("obs") {
        RgbColor::new(170, 0, 255)
    } else if proc.contains("valorant") || proc.contains("riot") {
        RgbColor::new(255, 70, 85)
    } else if proc.contains("telegram") {
        RgbColor::new(36, 161, 222)
    } else if proc.contains("blender") {
        RgbColor::new(245, 121, 42)
    } else if proc.contains("youtube") || tit.contains("youtube") {
        RgbColor::new(255, 0, 0)
    } else if proc.contains("netflix") || tit.contains("netflix") {
        RgbColor::new(229, 9, 20)
    } else if proc.contains("twitch") || tit.contains("twitch") {
        RgbColor::new(145, 70, 255)
    } else if proc.contains("windowsterminal")
        || proc.contains("powershell")
        || proc.contains("cmd")
    {
        RgbColor::new(0, 255, 128)
    } else if proc.contains("notion") {
        RgbColor::new(235, 235, 240)
    } else {
        if proc.is_empty() {
            return RgbColor::new(0, 210, 255);
        }
        let mut hash: u32 = 5381;
        for b in proc.bytes() {
            hash = ((hash << 5).wrapping_add(hash)).wrapping_add(b as u32);
        }
        let hue = (hash % 360) as f32;
        hsl_to_rgb(hue, 0.95, 0.52)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_layout_covers_all_39_leds_without_off_by_one_gap() {
        let layout = PanelLayout::default();
        assert_eq!(layout.total_slots(), 39);
        assert_eq!(layout.index_of(0, 0), Some(0));
        assert_eq!(layout.index_of(12, 2), Some(38));

        let mut frame = Vec::new();
        let white = RgbColor::new(255, 255, 255);
        render_grid_into(&layout, layout.total_slots(), &mut frame, |_r, _c| white);
        assert_eq!(frame.len(), 39);
        assert!(
            frame.iter().all(|&c| c == white),
            "every one of the 39 physical header LEDs must be lit with no dead index 0 or spillover"
        );
    }

    #[test]
    fn visualizer_lights_on_isolated_sub_bass_hit() {
        let layout = PanelLayout::default();
        let mut bands = vec![0.0f32; NUM_BANDS];
        // Pure sub-bass kick: only band 0 is active at 0.35 -> mean is 0.0145 (< 0.02),
        // which used to blank the entire visualizer!
        bands[0] = 0.35;

        let mut peaks = vec![0.0; 8];
        let mut games = crate::games::Games::new(3, 13);
        let mut out = Vec::new();
        let ctx = RenderContext {
            mode: AppMode::Visualizer,
            led_count: 39,
            brightness: 1.0,
            static_color: RgbColor::new(0, 210, 255),
            app_color: RgbColor::new(0, 210, 255),
            cpu_temp: None,
            tick: 0.0,
            dt: 1.0 / 60.0,
            audio_bands: &bands,
            layout: &layout,
            viz_style: VizStyle::Columns,
            marquee_template: &[],
            marquee_scroll: 0.0,
        };

        generate_frame(&ctx, &mut peaks, &mut games, &mut out);
        assert!(
            out.iter().any(|&c| c != RgbColor::BLACK),
            "isolated bass hit must light the bass column instead of triggering silence gate"
        );
    }

    #[test]
    fn app_mode_round_trips_all_variants() {
        let all = [
            AppMode::Smart,
            AppMode::Thermal,
            AppMode::Visualizer,
            AppMode::Coding,
            AppMode::Gaming,
            AppMode::Static,
            AppMode::Breathing,
            AppMode::Rainbow,
            AppMode::AppSync,
            AppMode::Text,
            AppMode::Snake,
            AppMode::Tetris,
            AppMode::Off,
        ];
        for m in all {
            assert_eq!(AppMode::from_str_opt(m.as_str()), Some(m));
        }
    }

    #[test]
    fn peak_decay_is_tick_rate_independent() {
        let layout = PanelLayout::default();
        let mut games = crate::games::Games::new(3, 13);
        let mut out = Vec::new();
        let bands_high = vec![0.9f32; NUM_BANDS];
        let bands_low = vec![0.1f32; NUM_BANDS];

        let mut peaks_30 = vec![0.0; 3];
        let mut peaks_120 = vec![0.0; 3];

        // Seed peaks to 0.9
        let seed_ctx = |dt: f32| RenderContext {
            mode: AppMode::Visualizer,
            led_count: 39,
            brightness: 1.0,
            static_color: RgbColor::new(0, 210, 255),
            app_color: RgbColor::new(0, 210, 255),
            cpu_temp: None,
            tick: 0.0,
            dt,
            audio_bands: &bands_high,
            layout: &layout,
            viz_style: VizStyle::Columns,
            marquee_template: &[],
            marquee_scroll: 0.0,
        };
        generate_frame(&seed_ctx(1.0 / 30.0), &mut peaks_30, &mut games, &mut out);
        generate_frame(&seed_ctx(1.0 / 120.0), &mut peaks_120, &mut games, &mut out);

        // Advance 0.5 seconds at 30 FPS (15 steps) vs 120 FPS (60 steps)
        let decay_ctx = |dt: f32| RenderContext {
            audio_bands: &bands_low,
            ..seed_ctx(dt)
        };
        for _ in 0..15 {
            generate_frame(&decay_ctx(1.0 / 30.0), &mut peaks_30, &mut games, &mut out);
        }
        for _ in 0..60 {
            generate_frame(&decay_ctx(1.0 / 120.0), &mut peaks_120, &mut games, &mut out);
        }

        assert!(
            (peaks_30[0] - peaks_120[0]).abs() < 1e-3,
            "peak decay drifted between 30 FPS ({}) and 120 FPS ({})",
            peaks_30[0],
            peaks_120[0]
        );
    }

    #[test]
    fn effective_target_zone_falls_back_when_zone_missing() {
        use crate::openrgb::ZoneInfo;

        let single_zone_dev = DeviceInfo {
            id: 0,
            name: "Single Strip".into(),
            vendor: "Generic".into(),
            description: String::new(),
            version: String::new(),
            serial: String::new(),
            location: String::new(),
            led_count: 30,
            active_mode: 0,
            zones: vec![ZoneInfo {
                id: 0,
                name: "Strip".into(),
                zone_type: 1,
                leds_min: 1,
                leds_max: 60,
                leds_count: 30,
            }],
        };

        // Must NOT black out a single-zone (zone 0) device when default target_zone is Some(1)
        assert_eq!(effective_target_zone(&single_zone_dev, Some(1)), None);
        assert_eq!(effective_target_zone(&single_zone_dev, Some(0)), Some(0));
        assert_eq!(effective_target_zone(&single_zone_dev, None), None);

        let multi_zone_mobo = DeviceInfo {
            zones: vec![
                ZoneInfo {
                    id: 0,
                    name: "SMD".into(),
                    zone_type: 0,
                    leds_min: 1,
                    leds_max: 1,
                    leds_count: 1,
                },
                ZoneInfo {
                    id: 1,
                    name: "ARGB Header 1".into(),
                    zone_type: 1,
                    leds_min: 0,
                    leds_max: 120,
                    leds_count: 39,
                },
            ],
            ..single_zone_dev
        };

        // Multi-zone boards keep the fast targeted path for zone 1
        assert_eq!(effective_target_zone(&multi_zone_mobo, Some(1)), Some(1));
        assert_eq!(effective_target_zone(&multi_zone_mobo, Some(2)), None);
    }
}
