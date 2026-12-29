use crate::openrgb::RgbColor;
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Condvar, Mutex,
};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Standard Govee / Telink BLE GATT service UUID.
#[cfg(windows)]
const GOVEE_SERVICE_UUID: u128 = 0x0001_0203_0405_0607_0809_0a0b_0c0d_1910;
/// Standard Govee / Telink BLE GATT write characteristic UUID.
#[cfg(windows)]
const GOVEE_WRITE_CHAR_UUID: u128 = 0x0001_0203_0405_0607_0809_0a0b_0c0d_2b11;

/// Minimum interval between consecutive BLE color writes (~13 Hz) to prevent
/// congestion and disconnects on Bluetooth LE strips like the H6178.
const MIN_WRITE_INTERVAL: Duration = Duration::from_millis(75);
/// Govee BLE firmware drops idle connections after ~10 seconds.
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(2);
/// How long an active BLE advertisement scan runs.
const SCAN_DURATION: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BleDeviceInfo {
    pub address: String,
    pub name: String,
    pub rssi: i16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BleStatusSnapshot {
    pub connected: bool,
    pub scanning: bool,
    pub device_address: Option<String>,
    pub device_name: Option<String>,
    pub status: String,
    pub discovered: Vec<BleDeviceInfo>,
}

/// Build a 20-byte Govee BLE packet with trailing XOR checksum.
pub fn build_packet(prefix: &[u8]) -> [u8; 20] {
    let mut pkt = [0u8; 20];
    let len = prefix.len().min(19);
    pkt[..len].copy_from_slice(&prefix[..len]);
    let mut xor = 0u8;
    for &b in &pkt[..19] {
        xor ^= b;
    }
    pkt[19] = xor;
    pkt
}

pub fn power_packet(on: bool) -> [u8; 20] {
    build_packet(&[0x33, 0x01, if on { 0x01 } else { 0x00 }])
}

pub fn brightness_packet(level_0_100: u8) -> [u8; 20] {
    build_packet(&[0x33, 0x04, level_0_100.min(100)])
}

pub fn color_packet(color: RgbColor) -> [u8; 20] {
    build_packet(&[0x33, 0x05, 0x02, color.r, color.g, color.b])
}

pub fn keepalive_packet() -> [u8; 20] {
    build_packet(&[0xAA, 0x01])
}

/// Match advertising names used by Govee H6178 and sibling Telink BLE strips.
pub fn is_govee_device_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    lower.starts_with("govee")
        || lower.starts_with("ihoment")
        || lower.starts_with("gbk_")
        || lower.starts_with("minger")
        || lower.contains("h6178")
}

/// Format a 48-bit Bluetooth address as `AA:BB:CC:DD:EE:FF`.
pub fn format_bt_addr(addr: u64) -> String {
    format!(
        "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
        (addr >> 40) & 0xFF,
        (addr >> 32) & 0xFF,
        (addr >> 24) & 0xFF,
        (addr >> 16) & 0xFF,
        (addr >> 8) & 0xFF,
        addr & 0xFF
    )
}

/// Parse a Bluetooth MAC address formatted as `AA:BB:CC:DD:EE:FF`, `AA-BB-...`, or hex.
pub fn parse_bt_addr(s: &str) -> Result<u64, String> {
    let cleaned: String = s
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect();
    if cleaned.len() != 12 {
        return Err(format!("Invalid Bluetooth MAC address: {}", s));
    }
    u64::from_str_radix(&cleaned, 16).map_err(|e| format!("Invalid MAC '{}': {}", s, e))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DesiredOutput {
    color: RgbColor,
    power_on: bool,
    brightness_pct: u8,
}

impl Default for DesiredOutput {
    fn default() -> Self {
        Self {
            color: RgbColor::BLACK,
            power_on: false,
            brightness_pct: 100,
        }
    }
}

struct SharedState {
    desired: DesiredOutput,
    target_addr: Option<u64>,
    target_name: Option<String>,
    connected: bool,
    scanning: bool,
    status: String,
    discovered: Vec<BleDeviceInfo>,
    /// Incremented whenever the user requests a reconnect/disconnect.
    generation: u64,
    dirty: bool,
}

pub struct GoveeBleManager {
    shared: Arc<(Mutex<SharedState>, Condvar)>,
    running: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl GoveeBleManager {
    pub fn new() -> Self {
        let state = SharedState {
            desired: DesiredOutput::default(),
            target_addr: None,
            target_name: None,
            connected: false,
            scanning: false,
            status: "Idle".into(),
            discovered: Vec::new(),
            generation: 0,
            dirty: false,
        };
        Self {
            shared: Arc::new((Mutex::new(state), Condvar::new())),
            running: Arc::new(AtomicBool::new(true)),
            worker: Mutex::new(None),
        }
    }

    pub fn start(&self) {
        let shared = Arc::clone(&self.shared);
        let running = Arc::clone(&self.running);
        let handle = std::thread::spawn(move || {
            worker_loop(shared, running);
        });
        if let Ok(mut slot) = self.worker.lock() {
            *slot = Some(handle);
        }
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
        let (lock, cvar) = &*self.shared;
        if let Ok(mut st) = lock.lock() {
            st.generation = st.generation.wrapping_add(1);
            cvar.notify_all();
        }
        if let Ok(mut slot) = self.worker.lock() {
            if let Some(handle) = slot.take() {
                let _ = handle.join();
            }
        }
    }

    /// Push the latest dominant RGB color from the 60/120 FPS tick engine.
    /// Non-blocking and lock-short so it never stalls OpenRGB output.
    pub fn set_target(&self, color: RgbColor, is_off: bool, brightness: f32) {
        let power_on = !is_off && (color.r | color.g | color.b) != 0;
        let brightness_pct = (brightness.clamp(0.0, 1.0) * 100.0).round() as u8;
        let next = DesiredOutput {
            color,
            power_on,
            brightness_pct,
        };

        let (lock, cvar) = &*self.shared;
        if let Ok(mut st) = lock.try_lock() {
            if st.desired != next {
                st.desired = next;
                st.dirty = true;
                if st.target_addr.is_some() {
                    cvar.notify_all();
                }
            }
        }
    }

    pub fn connect(&self, address: &str, name: Option<String>) -> Result<(String, Option<String>), String> {
        let addr = parse_bt_addr(address)?;
        let formatted = format_bt_addr(addr);
        let (lock, cvar) = &*self.shared;
        let mut st = lock.lock().map_err(|_| "BLE state lock poisoned".to_string())?;
        st.target_addr = Some(addr);
        st.target_name = name.clone().or_else(|| {
            st.discovered
                .iter()
                .find(|d| d.address == formatted)
                .map(|d| d.name.clone())
        });
        st.connected = false;
        st.status = format!("Connecting to {}...", st.target_name.as_deref().unwrap_or(&formatted));
        st.generation = st.generation.wrapping_add(1);
        st.dirty = true;
        let resolved_name = st.target_name.clone();
        cvar.notify_all();
        Ok((formatted, resolved_name))
    }

    pub fn disconnect(&self) {
        let (lock, cvar) = &*self.shared;
        if let Ok(mut st) = lock.lock() {
            st.target_addr = None;
            st.target_name = None;
            st.connected = false;
            st.status = "Disconnected".into();
            st.generation = st.generation.wrapping_add(1);
            cvar.notify_all();
        }
    }

    pub fn target_config(&self) -> (Option<String>, Option<String>) {
        let (lock, _) = &*self.shared;
        if let Ok(st) = lock.lock() {
            (st.target_addr.map(format_bt_addr), st.target_name.clone())
        } else {
            (None, None)
        }
    }

    pub fn snapshot(&self) -> BleStatusSnapshot {
        let (lock, _) = &*self.shared;
        if let Ok(st) = lock.lock() {
            BleStatusSnapshot {
                connected: st.connected,
                scanning: st.scanning,
                device_address: st.target_addr.map(format_bt_addr),
                device_name: st.target_name.clone(),
                status: st.status.clone(),
                discovered: st.discovered.clone(),
            }
        } else {
            BleStatusSnapshot {
                connected: false,
                scanning: false,
                device_address: None,
                device_name: None,
                status: "Unavailable".into(),
                discovered: Vec::new(),
            }
        }
    }

    /// Scan for nearby Govee BLE devices for ~4 seconds and return matches sorted by signal strength.
    pub fn scan(&self) -> Result<Vec<BleDeviceInfo>, String> {
        {
            let (lock, _) = &*self.shared;
            if let Ok(mut st) = lock.lock() {
                if st.scanning {
                    return Ok(st.discovered.clone());
                }
                st.scanning = true;
                st.status = "Scanning for Govee BLE devices...".into();
            }
        }

        let result = scan_platform_ble();

        {
            let (lock, _) = &*self.shared;
            if let Ok(mut st) = lock.lock() {
                st.scanning = false;
                match &result {
                    Ok(devs) => {
                        st.discovered = devs.clone();
                        st.status = if devs.is_empty() {
                            "No Govee BLE devices found".into()
                        } else {
                            format!("Found {} Govee BLE device(s)", devs.len())
                        };
                    }
                    Err(e) => {
                        st.status = format!("Scan error: {}", e);
                    }
                }
            }
        }

        result
    }
}

#[cfg(windows)]
fn scan_platform_ble() -> Result<Vec<BleDeviceInfo>, String> {
    use std::collections::HashMap;
    use windows::Devices::Bluetooth::Advertisement::{
        BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher,
        BluetoothLEScanningMode,
    };
    use windows::Foundation::TypedEventHandler;

    let found: Arc<Mutex<HashMap<u64, BleDeviceInfo>>> = Arc::new(Mutex::new(HashMap::new()));
    let found_cb = Arc::clone(&found);

    let watcher = BluetoothLEAdvertisementWatcher::new()
        .map_err(|e| format!("Failed to create BLE watcher: {}", e))?;
    let _ = watcher.SetScanningMode(BluetoothLEScanningMode::Active);

    let token = watcher
        .Received(&TypedEventHandler::<
            BluetoothLEAdvertisementWatcher,
            BluetoothLEAdvertisementReceivedEventArgs,
        >::new(move |_sender, args| {
            let Some(args) = args.as_ref() else {
                return Ok(());
            };
            let addr = args.BluetoothAddress().unwrap_or(0);
            if addr == 0 {
                return Ok(());
            }
            let rssi = args.RawSignalStrengthInDBm().unwrap_or(-127);
            let name = args
                .Advertisement()
                .and_then(|adv| adv.LocalName())
                .map(|s| s.to_string())
                .unwrap_or_default();

            if !is_govee_device_name(&name) {
                return Ok(());
            }

            if let Ok(mut map) = found_cb.lock() {
                map.insert(
                    addr,
                    BleDeviceInfo {
                        address: format_bt_addr(addr),
                        name,
                        rssi,
                    },
                );
            }
            Ok(())
        }))
        .map_err(|e| format!("Failed to attach BLE scan handler: {}", e))?;

    watcher
        .Start()
        .map_err(|e| format!("Failed to start BLE scan (is Bluetooth enabled?): {}", e))?;
    std::thread::sleep(SCAN_DURATION);
    let _ = watcher.Stop();
    let _ = watcher.RemoveReceived(token);

    let mut list: Vec<BleDeviceInfo> = found
        .lock()
        .map(|m| m.values().cloned().collect())
        .unwrap_or_default();
    list.sort_by(|a, b| b.rssi.cmp(&a.rssi));
    Ok(list)
}

#[cfg(not(windows))]
fn scan_platform_ble() -> Result<Vec<BleDeviceInfo>, String> {
    Err("Govee BLE scanning is currently supported on Windows only".into())
}

#[cfg(windows)]
struct WinBleSession {
    _device: windows::Devices::Bluetooth::BluetoothLEDevice,
    characteristic:
        windows::Devices::Bluetooth::GenericAttributeProfile::GattCharacteristic,
}

#[cfg(windows)]
impl WinBleSession {
    fn connect(addr: u64) -> Result<Self, String> {
        use windows::core::GUID;
        use windows::Devices::Bluetooth::{
            BluetoothCacheMode, BluetoothLEDevice,
        };
        use windows::Devices::Bluetooth::GenericAttributeProfile::GattCommunicationStatus;

        let device = BluetoothLEDevice::FromBluetoothAddressAsync(addr)
            .map_err(|e| format!("BLE connect error: {}", e))?
            .get()
            .map_err(|e| format!("Could not open BLE device: {}", e))?;

        let service_uuid = GUID::from_u128(GOVEE_SERVICE_UUID);
        let svc_result = device
            .GetGattServicesForUuidWithCacheModeAsync(service_uuid, BluetoothCacheMode::Uncached)
            .map_err(|e| format!("GATT service query failed: {}", e))?
            .get()
            .map_err(|e| format!("GATT service fetch failed: {}", e))?;

        if svc_result.Status().ok() != Some(GattCommunicationStatus::Success) {
            return Err("Could not reach Govee GATT service (device out of range or busy)".into());
        }

        let services = svc_result
            .Services()
            .map_err(|e| format!("Failed reading GATT services: {}", e))?;
        if services.Size().unwrap_or(0) == 0 {
            return Err("Govee control service UUID not found on device".into());
        }
        let service = services
            .GetAt(0)
            .map_err(|e| format!("Failed accessing GATT service: {}", e))?;

        let char_uuid = GUID::from_u128(GOVEE_WRITE_CHAR_UUID);
        let ch_result = service
            .GetCharacteristicsForUuidWithCacheModeAsync(char_uuid, BluetoothCacheMode::Uncached)
            .map_err(|e| format!("GATT characteristic query failed: {}", e))?
            .get()
            .map_err(|e| format!("GATT characteristic fetch failed: {}", e))?;

        if ch_result.Status().ok() != Some(GattCommunicationStatus::Success) {
            return Err("Could not query Govee write characteristic".into());
        }

        let chars = ch_result
            .Characteristics()
            .map_err(|e| format!("Failed reading GATT characteristics: {}", e))?;
        if chars.Size().unwrap_or(0) == 0 {
            return Err("Govee write characteristic UUID not found".into());
        }
        let characteristic = chars
            .GetAt(0)
            .map_err(|e| format!("Failed accessing write characteristic: {}", e))?;

        Ok(Self {
            _device: device,
            characteristic,
        })
    }

    fn write_packet(&self, packet: &[u8; 20]) -> Result<(), String> {
        use windows::Devices::Bluetooth::GenericAttributeProfile::{
            GattCommunicationStatus, GattWriteOption,
        };
        use windows::Storage::Streams::DataWriter;

        let writer = DataWriter::new().map_err(|e| format!("DataWriter init failed: {}", e))?;
        writer
            .WriteBytes(packet)
            .map_err(|e| format!("DataWriter write failed: {}", e))?;
        let buffer = writer
            .DetachBuffer()
            .map_err(|e| format!("Buffer detach failed: {}", e))?;

        let status = self
            .characteristic
            .WriteValueWithOptionAsync(&buffer, GattWriteOption::WriteWithoutResponse)
            .map_err(|e| format!("BLE write start failed: {}", e))?
            .get()
            .map_err(|e| format!("BLE write failed: {}", e))?;

        if status != GattCommunicationStatus::Success {
            return Err(format!("BLE write rejected (status {:?})", status));
        }
        Ok(())
    }
}

#[cfg(not(windows))]
struct WinBleSession;

#[cfg(not(windows))]
impl WinBleSession {
    fn connect(_addr: u64) -> Result<Self, String> {
        Err("Govee BLE is currently supported on Windows only".into())
    }

    fn write_packet(&self, _packet: &[u8; 20]) -> Result<(), String> {
        Err("Govee BLE is currently supported on Windows only".into())
    }
}

fn worker_loop(shared: Arc<(Mutex<SharedState>, Condvar)>, running: Arc<AtomicBool>) {
    let mut session: Option<WinBleSession> = None;
    let mut session_addr: Option<u64> = None;
    let mut session_gen: u64 = 0;
    let mut last_sent: Option<DesiredOutput> = None;
    let mut last_write_at = Instant::now() - MIN_WRITE_INTERVAL;
    let mut last_keepalive_at = Instant::now();
    let mut next_reconnect_at = Instant::now();

    while running.load(Ordering::Relaxed) {
        let (target_addr, target_gen, desired) = {
            let (lock, cvar) = &*shared;
            let mut st = lock.lock().unwrap();

            loop {
                if !running.load(Ordering::Relaxed) {
                    return;
                }
                if st.target_addr.is_none() {
                    if session.is_some() {
                        session = None;
                        session_addr = None;
                        last_sent = None;
                        st.connected = false;
                    }
                    let (new_st, _) = cvar.wait(st).unwrap();
                    st = new_st;
                    continue;
                }

                // Wait briefly between writes or until config changes / keepalive due.
                let now = Instant::now();
                let wait_dur = if session.is_none() {
                    next_reconnect_at.saturating_duration_since(now)
                } else if st.dirty || st.generation != session_gen {
                    let next_write = last_write_at + MIN_WRITE_INTERVAL;
                    next_write.saturating_duration_since(now)
                } else {
                    let next_ka = last_keepalive_at + KEEPALIVE_INTERVAL;
                    next_ka.saturating_duration_since(now)
                };

                if wait_dur.is_zero() {
                    break;
                }
                let (new_st, _) = cvar.wait_timeout(st, wait_dur).unwrap();
                st = new_st;
            }

            st.dirty = false;
            (st.target_addr, st.generation, st.desired)
        };

        let Some(addr) = target_addr else {
            continue;
        };

        // Drop stale session if user changed target device or triggered reconnect.
        if session_addr != Some(addr) || session_gen != target_gen {
            session = None;
            session_addr = Some(addr);
            session_gen = target_gen;
            last_sent = None;
            next_reconnect_at = Instant::now();
        }

        // Connect if needed.
        if session.is_none() {
            match WinBleSession::connect(addr) {
                Ok(s) => {
                    log::info!("Connected to Govee BLE device {}", format_bt_addr(addr));
                    session = Some(s);
                    last_sent = None;
                    last_keepalive_at = Instant::now();
                    let (lock, _) = &*shared;
                    if let Ok(mut st) = lock.lock() {
                        if st.generation == target_gen {
                            st.connected = true;
                            st.status = format!(
                                "Connected to {}",
                                st.target_name
                                    .as_deref()
                                    .unwrap_or(&format_bt_addr(addr))
                            );
                        }
                    }
                }
                Err(e) => {
                    log::warn!("Govee BLE connect failed ({}): {}", format_bt_addr(addr), e);
                    next_reconnect_at = Instant::now() + Duration::from_secs(3);
                    let (lock, _) = &*shared;
                    if let Ok(mut st) = lock.lock() {
                        if st.generation == target_gen {
                            st.connected = false;
                            st.status = format!("Retrying ({})", e);
                        }
                    }
                    continue;
                }
            }
        }

        let Some(ref s) = session else {
            continue;
        };

        let mut write_err: Option<String> = None;
        let changed_power = last_sent.map(|p| p.power_on) != Some(desired.power_on);
        let changed_brightness =
            last_sent.map(|p| p.brightness_pct) != Some(desired.brightness_pct);
        let changed_color = last_sent.map(|p| p.color) != Some(desired.color);

        if changed_power {
            if let Err(e) = s.write_packet(&power_packet(desired.power_on)) {
                write_err = Some(e);
            }
        }
        if write_err.is_none() && desired.power_on && changed_brightness {
            if let Err(e) = s.write_packet(&brightness_packet(desired.brightness_pct)) {
                write_err = Some(e);
            }
        }
        if write_err.is_none() && desired.power_on && (changed_color || changed_power) {
            if let Err(e) = s.write_packet(&color_packet(desired.color)) {
                write_err = Some(e);
            }
        }

        let now = Instant::now();
        if changed_power || changed_brightness || changed_color {
            last_write_at = now;
            last_keepalive_at = now;
            if write_err.is_none() {
                last_sent = Some(desired);
            }
        } else if last_keepalive_at.elapsed() >= KEEPALIVE_INTERVAL {
            if let Err(e) = s.write_packet(&keepalive_packet()) {
                write_err = Some(e);
            } else {
                last_keepalive_at = now;
            }
        }

        if let Some(e) = write_err {
            log::warn!("Govee BLE write failed, reconnecting: {}", e);
            session = None;
            last_sent = None;
            next_reconnect_at = Instant::now() + Duration::from_secs(2);
            let (lock, _) = &*shared;
            if let Ok(mut st) = lock.lock() {
                if st.generation == target_gen {
                    st.connected = false;
                    st.status = format!("Connection lost, retrying... ({})", e);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn govee_packets_have_valid_xor_checksum() {
        let on = power_packet(true);
        assert_eq!(&on[..3], &[0x33, 0x01, 0x01]);
        assert_eq!(on[19], 0x33);

        let off = power_packet(false);
        assert_eq!(&off[..3], &[0x33, 0x01, 0x00]);
        assert_eq!(off[19], 0x32);

        let bright = brightness_packet(150);
        assert_eq!(&bright[..3], &[0x33, 0x04, 100]);
        assert_eq!(bright[19], 0x33 ^ 0x04 ^ 100);

        let rgb = color_packet(RgbColor::new(0x12, 0x34, 0x56));
        assert_eq!(&rgb[..6], &[0x33, 0x05, 0x02, 0x12, 0x34, 0x56]);
        let expected_xor = 0x33 ^ 0x05 ^ 0x02 ^ 0x12 ^ 0x34 ^ 0x56;
        assert_eq!(rgb[19], expected_xor);

        let ka = keepalive_packet();
        assert_eq!(&ka[..2], &[0xAA, 0x01]);
        assert_eq!(ka[19], 0xAB);
    }

    #[test]
    fn matches_govee_h6178_and_sibling_names() {
        assert!(is_govee_device_name("Govee_H6178_A1B2"));
        assert!(is_govee_device_name("ihoment_H6178_1234"));
        assert!(is_govee_device_name("GBK_H6178_9999"));
        assert!(is_govee_device_name("Minger_H6178"));
        assert!(!is_govee_device_name(""));
        assert!(!is_govee_device_name("AirPods Pro"));
        assert!(!is_govee_device_name("Samsung TV"));
    }

    #[test]
    fn bt_addr_round_trips() {
        let addr = parse_bt_addr("A4:C1:38:12:34:56").unwrap();
        assert_eq!(format_bt_addr(addr), "A4:C1:38:12:34:56");
        assert_eq!(parse_bt_addr("a4c138123456").unwrap(), addr);
        assert!(parse_bt_addr("not-a-mac").is_err());
    }
}
