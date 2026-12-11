use byteorder::{LittleEndian, ReadBytesExt, WriteBytesExt};
use serde::{Deserialize, Serialize};
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

pub const ORGB_MAGIC: &[u8; 4] = b"ORGB";
pub const ORGB_DEFAULT_PORT: u16 = 6742;

// OpenRGB SDK command IDs
pub const REQUEST_CONTROLLER_COUNT: u32 = 0;
pub const REQUEST_CONTROLLER_DATA: u32 = 1;
pub const REQUEST_PROTOCOL_VERSION: u32 = 40;
pub const SET_CLIENT_NAME: u32 = 50;
pub const DEVICE_LIST_UPDATED: u32 = 100;
pub const RGBCONTROLLER_RESIZEZONE: u32 = 1000;
pub const RGBCONTROLLER_UPDATELEDS: u32 = 1050;
pub const RGBCONTROLLER_UPDATEZONELEDS: u32 = 1051;
pub const RGBCONTROLLER_SETCUSTOMMODE: u32 = 1100;

/// Maximum protocol version this client speaks.
const CLIENT_PROTOCOL_VERSION: u32 = 3;

/// Hard cap on incoming packet payload allocation (4 MiB) so a corrupted header
/// cannot trigger an OOM panic.
const MAX_PACKET_SIZE: usize = 4 * 1024 * 1024;

/// Maximum unsolicited packets skipped while waiting for a single RPC reply.
const MAX_SKIPPED_EVENTS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbColor {
    pub const BLACK: Self = Self { r: 0, g: 0, b: 0 };

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub const fn to_bytes(self) -> [u8; 4] {
        [self.r, self.g, self.b, 0]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneInfo {
    pub id: u32,
    pub name: String,
    pub zone_type: i32,
    pub leds_min: u32,
    pub leds_max: u32,
    pub leds_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: u32,
    pub name: String,
    pub vendor: String,
    pub description: String,
    pub version: String,
    pub serial: String,
    pub location: String,
    pub led_count: u32,
    pub active_mode: i32,
    pub zones: Vec<ZoneInfo>,
}

pub struct OpenRgbClient {
    stream: TcpStream,
    protocol_version: u32,
    /// Reusable send buffer so hot-path LED updates perform zero heap allocations
    /// and a single coalesced `write_all` syscall.
    tx_buf: Vec<u8>,
    /// Set whenever the server broadcasts `DEVICE_LIST_UPDATED` (cmd 100).
    device_list_dirty: bool,
}

impl OpenRgbClient {
    pub fn connect(host: &str, port: u16) -> Result<Self, String> {
        let addr: SocketAddr = format!("{}:{}", host, port)
            .parse()
            .map_err(|e| format!("Invalid address {}:{}: {}", host, port, e))?;
        let stream = TcpStream::connect_timeout(&addr, Duration::from_millis(500))
            .map_err(|e| format!("Could not connect to OpenRGB at {}:{}: {}", host, port, e))?;
        Self::from_stream(stream)
    }

    fn from_stream(stream: TcpStream) -> Result<Self, String> {
        stream.set_nodelay(true).ok();
        stream.set_read_timeout(Some(Duration::from_secs(3))).ok();
        stream.set_write_timeout(Some(Duration::from_secs(3))).ok();

        let mut client = Self {
            stream,
            protocol_version: CLIENT_PROTOCOL_VERSION,
            tx_buf: Vec::with_capacity(2048),
            device_list_dirty: false,
        };
        client.set_client_name("betterRGB")?;
        if let Ok(ver) = client.negotiate_protocol_version(CLIENT_PROTOCOL_VERSION) {
            client.protocol_version = ver.min(CLIENT_PROTOCOL_VERSION);
        }
        Ok(client)
    }

    /// Write a single coalesced OpenRGB packet (16-byte header + payload) in one syscall.
    fn write_packet(&mut self, device_id: u32, command_id: u32, data: &[u8]) -> Result<(), String> {
        self.tx_buf.clear();
        self.tx_buf.reserve(16 + data.len());
        self.tx_buf.extend_from_slice(ORGB_MAGIC);
        self.tx_buf
            .write_u32::<LittleEndian>(device_id)
            .map_err(|e| e.to_string())?;
        self.tx_buf
            .write_u32::<LittleEndian>(command_id)
            .map_err(|e| e.to_string())?;
        self.tx_buf
            .write_u32::<LittleEndian>(data.len() as u32)
            .map_err(|e| e.to_string())?;
        self.tx_buf.extend_from_slice(data);

        self.stream
            .write_all(&self.tx_buf)
            .map_err(|e| e.to_string())
    }

    fn read_packet_header(&mut self) -> Result<(u32, u32, u32), String> {
        let mut header = [0u8; 16];
        self.stream
            .read_exact(&mut header)
            .map_err(|e| format!("Header read failed: {}", e))?;

        if &header[0..4] != ORGB_MAGIC {
            return Err("Invalid OpenRGB magic header".into());
        }

        let mut cursor = &header[4..];
        let device_id = cursor
            .read_u32::<LittleEndian>()
            .map_err(|e| e.to_string())?;
        let command_id = cursor
            .read_u32::<LittleEndian>()
            .map_err(|e| e.to_string())?;
        let data_size = cursor
            .read_u32::<LittleEndian>()
            .map_err(|e| e.to_string())?;

        Ok((device_id, command_id, data_size))
    }

    /// Read packets until one matching `expected_cmd` arrives, transparently
    /// draining unsolicited `DEVICE_LIST_UPDATED` broadcasts so the TCP stream
    /// never loses framing synchronization.
    fn read_response(&mut self, expected_cmd: u32) -> Result<Vec<u8>, String> {
        for _ in 0..MAX_SKIPPED_EVENTS {
            let (_, cmd, size) = self.read_packet_header()?;
            let len = size as usize;
            if len > MAX_PACKET_SIZE {
                return Err(format!("OpenRGB packet too large: {} bytes", len));
            }
            let mut payload = vec![0u8; len];
            if len > 0 {
                self.stream
                    .read_exact(&mut payload)
                    .map_err(|e| format!("Payload read failed: {}", e))?;
            }
            if cmd == DEVICE_LIST_UPDATED {
                self.device_list_dirty = true;
                continue;
            }
            if cmd == expected_cmd {
                return Ok(payload);
            }
            log::debug!(
                "Skipping unexpected OpenRGB packet cmd={} while awaiting cmd={}",
                cmd,
                expected_cmd
            );
        }
        Err(format!(
            "Exceeded max skipped events awaiting OpenRGB cmd {}",
            expected_cmd
        ))
    }

    /// Non-blocking check for unsolicited `DEVICE_LIST_UPDATED` notifications
    /// waiting on the socket. Consumes the dirty flag if set.
    pub fn take_device_list_updated(&mut self) -> Result<bool, String> {
        if self.stream.set_nonblocking(true).is_ok() {
            let mut peek_hdr = [0u8; 16];
            loop {
                match self.stream.peek(&mut peek_hdr) {
                    Ok(n) if n >= 16 => {
                        // Switch back to blocking to consume the full packet cleanly.
                        let _ = self.stream.set_nonblocking(false);
                        let (_, cmd, size) = self.read_packet_header()?;
                        let len = size as usize;
                        if len > MAX_PACKET_SIZE {
                            return Err(format!("OpenRGB async packet too large: {}", len));
                        }
                        if len > 0 {
                            let mut discard = vec![0u8; len];
                            self.stream
                                .read_exact(&mut discard)
                                .map_err(|e| e.to_string())?;
                        }
                        if cmd == DEVICE_LIST_UPDATED {
                            self.device_list_dirty = true;
                        }
                        if self.stream.set_nonblocking(true).is_err() {
                            break;
                        }
                    }
                    Ok(0) => {
                        let _ = self.stream.set_nonblocking(false);
                        return Err("OpenRGB server closed connection".into());
                    }
                    Ok(_) => break,
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(e) => {
                        let _ = self.stream.set_nonblocking(false);
                        return Err(format!("Socket check failed: {}", e));
                    }
                }
            }
            let _ = self.stream.set_nonblocking(false);
        }

        let dirty = self.device_list_dirty;
        self.device_list_dirty = false;
        Ok(dirty)
    }

    fn negotiate_protocol_version(&mut self, requested: u32) -> Result<u32, String> {
        let req = requested.to_le_bytes();
        self.write_packet(0, REQUEST_PROTOCOL_VERSION, &req)?;
        let payload = self.read_response(REQUEST_PROTOCOL_VERSION)?;
        if payload.len() < 4 {
            return Err("Unexpected packet size for protocol version".into());
        }
        (&payload[..4])
            .read_u32::<LittleEndian>()
            .map_err(|e| e.to_string())
    }

    pub fn set_client_name(&mut self, name: &str) -> Result<(), String> {
        let mut data = Vec::with_capacity(name.len() + 1);
        data.extend_from_slice(name.as_bytes());
        data.push(0);
        self.write_packet(0, SET_CLIENT_NAME, &data)
    }

    pub fn get_controller_count(&mut self) -> Result<u32, String> {
        self.write_packet(0, REQUEST_CONTROLLER_COUNT, &[])?;
        let payload = self.read_response(REQUEST_CONTROLLER_COUNT)?;
        if payload.len() < 4 {
            return Err("Unexpected packet size for controller count".into());
        }
        (&payload[..4])
            .read_u32::<LittleEndian>()
            .map_err(|e| e.to_string())
    }

    pub fn get_controller_data(&mut self, device_id: u32) -> Result<DeviceInfo, String> {
        let req_ver = self.protocol_version;
        self.write_packet(device_id, REQUEST_CONTROLLER_DATA, &req_ver.to_le_bytes())?;

        let payload = self.read_response(REQUEST_CONTROLLER_DATA)?;
        let mut cursor = &payload[..];

        if cursor.len() >= 4 {
            let _total_size = cursor.read_u32::<LittleEndian>().unwrap_or(0);
        }
        let _dev_type = cursor.read_i32::<LittleEndian>().unwrap_or(0);
        let name = read_string(&mut cursor);
        let vendor = if req_ver >= 1 {
            read_string(&mut cursor)
        } else {
            String::new()
        };
        let description = read_string(&mut cursor);
        let version = read_string(&mut cursor);
        let serial = read_string(&mut cursor);
        let location = read_string(&mut cursor);

        let modes_count = cursor.read_u16::<LittleEndian>().unwrap_or(0);
        let active_mode = cursor.read_i32::<LittleEndian>().unwrap_or(0);

        for _ in 0..modes_count {
            let _mode_name = read_string(&mut cursor);
            let _mode_val = cursor.read_i32::<LittleEndian>().unwrap_or(0);
            let _mode_flags = cursor.read_u32::<LittleEndian>().unwrap_or(0);
            let _speed_min = cursor.read_u32::<LittleEndian>().unwrap_or(0);
            let _speed_max = cursor.read_u32::<LittleEndian>().unwrap_or(0);
            if req_ver >= 3 {
                let _brightness_min = cursor.read_u32::<LittleEndian>().unwrap_or(0);
                let _brightness_max = cursor.read_u32::<LittleEndian>().unwrap_or(0);
            }
            let _colors_min = cursor.read_u32::<LittleEndian>().unwrap_or(0);
            let _colors_max = cursor.read_u32::<LittleEndian>().unwrap_or(0);
            let _speed = cursor.read_u32::<LittleEndian>().unwrap_or(0);
            if req_ver >= 3 {
                let _brightness = cursor.read_u32::<LittleEndian>().unwrap_or(0);
            }
            let _direction = cursor.read_u32::<LittleEndian>().unwrap_or(0);
            let _color_mode = cursor.read_u32::<LittleEndian>().unwrap_or(0);
            let colors_count = cursor.read_u16::<LittleEndian>().unwrap_or(0);
            let skip = (colors_count as usize) * 4;
            if cursor.len() >= skip {
                cursor = &cursor[skip..];
            } else {
                cursor = &[];
            }
        }

        let zones_count = cursor.read_u16::<LittleEndian>().unwrap_or(0);
        let mut zones = Vec::with_capacity(zones_count as usize);
        for z_idx in 0..zones_count {
            let zone_name = read_string(&mut cursor);
            let zone_type = cursor.read_i32::<LittleEndian>().unwrap_or(0);
            let leds_min = cursor.read_u32::<LittleEndian>().unwrap_or(0);
            let leds_max = cursor.read_u32::<LittleEndian>().unwrap_or(0);
            let leds_count = cursor.read_u32::<LittleEndian>().unwrap_or(0);
            let mat_len = cursor.read_u16::<LittleEndian>().unwrap_or(0);
            if mat_len > 0 && cursor.len() >= mat_len as usize {
                cursor = &cursor[mat_len as usize..];
            }
            zones.push(ZoneInfo {
                id: z_idx as u32,
                name: zone_name,
                zone_type,
                leds_min,
                leds_max,
                leds_count,
            });
        }

        let leds_count = cursor.read_u16::<LittleEndian>().unwrap_or(0);
        for _ in 0..leds_count {
            let _ = read_string(&mut cursor);
            let _ = cursor.read_u32::<LittleEndian>().unwrap_or(0);
        }

        let _colors_count = cursor.read_u16::<LittleEndian>().unwrap_or(0);

        Ok(DeviceInfo {
            id: device_id,
            name,
            vendor,
            description,
            version,
            serial,
            location,
            led_count: leds_count as u32,
            active_mode,
            zones,
        })
    }

    pub fn resize_zone(&mut self, device_id: u32, zone_id: u32, size: u32) -> Result<(), String> {
        let mut data = [0u8; 8];
        data[0..4].copy_from_slice(&(zone_id as i32).to_le_bytes());
        data[4..8].copy_from_slice(&(size as i32).to_le_bytes());
        self.write_packet(device_id, RGBCONTROLLER_RESIZEZONE, &data)
    }

    /// Zero-allocation, single-syscall full-device LED update.
    pub fn update_leds(&mut self, device_id: u32, colors: &[RgbColor]) -> Result<(), String> {
        let body_len = 6 + colors.len() * 4;
        self.tx_buf.clear();
        self.tx_buf.reserve(16 + body_len);

        // OpenRGB 16-byte header
        self.tx_buf.extend_from_slice(ORGB_MAGIC);
        self.tx_buf.extend_from_slice(&device_id.to_le_bytes());
        self.tx_buf
            .extend_from_slice(&RGBCONTROLLER_UPDATELEDS.to_le_bytes());
        self.tx_buf
            .extend_from_slice(&(body_len as u32).to_le_bytes());

        // Payload: data_size (u32) + num_colors (u16) + RGB0[n]
        self.tx_buf
            .extend_from_slice(&(body_len as u32).to_le_bytes());
        self.tx_buf
            .extend_from_slice(&(colors.len() as u16).to_le_bytes());
        for &c in colors {
            self.tx_buf.extend_from_slice(&c.to_bytes());
        }

        self.stream
            .write_all(&self.tx_buf)
            .map_err(|e| e.to_string())
    }

    /// Zero-allocation, single-syscall per-zone LED update (`RGBCONTROLLER_UPDATEZONELEDS`).
    /// Updating only active zones dramatically lowers USB HID traffic on multi-header
    /// motherboards (e.g. 2 HID packets instead of 7–19 on ASUS Aura USB).
    pub fn update_zone_leds(
        &mut self,
        device_id: u32,
        zone_id: u32,
        colors: &[RgbColor],
    ) -> Result<(), String> {
        let body_len = 10 + colors.len() * 4;
        self.tx_buf.clear();
        self.tx_buf.reserve(16 + body_len);

        // OpenRGB 16-byte header
        self.tx_buf.extend_from_slice(ORGB_MAGIC);
        self.tx_buf.extend_from_slice(&device_id.to_le_bytes());
        self.tx_buf
            .extend_from_slice(&RGBCONTROLLER_UPDATEZONELEDS.to_le_bytes());
        self.tx_buf
            .extend_from_slice(&(body_len as u32).to_le_bytes());

        // Payload: data_size (u32) + zone_id (i32) + num_colors (u16) + RGB0[n]
        self.tx_buf
            .extend_from_slice(&(body_len as u32).to_le_bytes());
        self.tx_buf
            .extend_from_slice(&(zone_id as i32).to_le_bytes());
        self.tx_buf
            .extend_from_slice(&(colors.len() as u16).to_le_bytes());
        for &c in colors {
            self.tx_buf.extend_from_slice(&c.to_bytes());
        }

        self.stream
            .write_all(&self.tx_buf)
            .map_err(|e| e.to_string())
    }

    pub fn set_custom_mode(&mut self, device_id: u32) -> Result<(), String> {
        self.write_packet(device_id, RGBCONTROLLER_SETCUSTOMMODE, &[])
    }
}

fn read_string(cursor: &mut &[u8]) -> String {
    if cursor.len() < 2 {
        return String::new();
    }
    let length = cursor.read_u16::<LittleEndian>().unwrap_or(0) as usize;
    if length == 0 || cursor.len() < length {
        return String::new();
    }
    let str_bytes = &cursor[..length.saturating_sub(1)];
    let result = String::from_utf8_lossy(str_bytes).to_string();
    *cursor = &cursor[length..];
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn write_mock_pkt(s: &mut TcpStream, dev: u32, cmd: u32, body: &[u8]) {
        let mut buf = Vec::with_capacity(16 + body.len());
        buf.extend_from_slice(ORGB_MAGIC);
        buf.extend_from_slice(&dev.to_le_bytes());
        buf.extend_from_slice(&cmd.to_le_bytes());
        buf.extend_from_slice(&(body.len() as u32).to_le_bytes());
        buf.extend_from_slice(body);
        s.write_all(&buf).unwrap();
    }

    fn read_mock_pkt(s: &mut TcpStream) -> (u32, u32, Vec<u8>) {
        let mut hdr = [0u8; 16];
        s.read_exact(&mut hdr).unwrap();
        assert_eq!(&hdr[0..4], ORGB_MAGIC);
        let dev = u32::from_le_bytes(hdr[4..8].try_into().unwrap());
        let cmd = u32::from_le_bytes(hdr[8..12].try_into().unwrap());
        let len = u32::from_le_bytes(hdr[12..16].try_into().unwrap()) as usize;
        let mut body = vec![0u8; len];
        if len > 0 {
            s.read_exact(&mut body).unwrap();
        }
        (dev, cmd, body)
    }

    #[test]
    fn skips_unsolicited_device_list_updated_without_desync() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            // 1. SET_CLIENT_NAME
            let (_, cmd, _) = read_mock_pkt(&mut s);
            assert_eq!(cmd, SET_CLIENT_NAME);
            // 2. REQUEST_PROTOCOL_VERSION
            let (_, cmd, _) = read_mock_pkt(&mut s);
            assert_eq!(cmd, REQUEST_PROTOCOL_VERSION);
            write_mock_pkt(&mut s, 0, REQUEST_PROTOCOL_VERSION, &3u32.to_le_bytes());
            // 3. REQUEST_CONTROLLER_COUNT — inject an unsolicited DEVICE_LIST_UPDATED right before the reply!
            let (_, cmd, _) = read_mock_pkt(&mut s);
            assert_eq!(cmd, REQUEST_CONTROLLER_COUNT);
            write_mock_pkt(&mut s, 0, DEVICE_LIST_UPDATED, &[]);
            write_mock_pkt(&mut s, 0, REQUEST_CONTROLLER_COUNT, &2u32.to_le_bytes());
        });

        let mut client = OpenRgbClient::connect("127.0.0.1", addr.port()).unwrap();
        let count = client.get_controller_count().unwrap();
        assert_eq!(count, 2);
        assert!(
            client.device_list_dirty,
            "unsolicited DEVICE_LIST_UPDATED must set dirty flag"
        );
        server.join().unwrap();
    }

    #[test]
    fn update_zone_leds_wire_format_is_exact() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = read_mock_pkt(&mut s); // client name
            let _ = read_mock_pkt(&mut s); // proto ver
            write_mock_pkt(&mut s, 0, REQUEST_PROTOCOL_VERSION, &3u32.to_le_bytes());

            let (dev, cmd, body) = read_mock_pkt(&mut s);
            assert_eq!(dev, 0);
            assert_eq!(cmd, RGBCONTROLLER_UPDATEZONELEDS);
            // 4 (size) + 4 (zone_id) + 2 (count) + 2 * 4 (colors) = 18 bytes
            assert_eq!(body.len(), 18);
            assert_eq!(u32::from_le_bytes(body[0..4].try_into().unwrap()), 18);
            assert_eq!(i32::from_le_bytes(body[4..8].try_into().unwrap()), 1);
            assert_eq!(u16::from_le_bytes(body[8..10].try_into().unwrap()), 2);
            assert_eq!(&body[10..14], &[255, 0, 128, 0]);
            assert_eq!(&body[14..18], &[10, 20, 30, 0]);
        });

        let mut client = OpenRgbClient::connect("127.0.0.1", addr.port()).unwrap();
        client
            .update_zone_leds(
                0,
                1,
                &[RgbColor::new(255, 0, 128), RgbColor::new(10, 20, 30)],
            )
            .unwrap();
        server.join().unwrap();
    }
}
