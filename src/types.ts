import {
  AppWindow,
  Blocks,
  Code,
  Flame,
  Gamepad2,
  Palette,
  Radio,
  Sparkles,
  Type,
  Volume2,
  Waves,
} from "lucide-react";

export type TabId =
  | "lighting"
  | "diagnostics"
  | "debug"
  | "profiles"
  | "settings";

export interface RgbColor {
  r: number;
  g: number;
  b: number;
}

export interface ZoneInfo {
  id: number;
  name: string;
  zone_type: number;
  leds_min: number;
  leds_max: number;
  leds_count: number;
}

export interface DeviceInfo {
  id: number;
  name: string;
  vendor: string;
  description: string;
  led_count: number;
  zones?: ZoneInfo[];
}

export interface PanelLayout {
  lanes: number;
  leds_per_lane: number;
  first_index: number;
  serpentine: boolean;
  bass_at_top: boolean;
}

export interface BleDeviceInfo {
  address: string;
  name: string;
  rssi: number;
}

export interface AppStatePayload {
  state_version: number;
  connected: boolean;
  active_mode: string;
  brightness: number;
  static_color: RgbColor;
  current_color: RgbColor;
  cpu_usage: number;
  cpu_temp: number | null;
  active_app: string;
  is_coding_detected: boolean;
  is_gaming_detected: boolean;
  devices: DeviceInfo[];
  led_count: number;
  audio_bands: number[];
  audio_sensitivity: number;
  app_color: RgbColor;
  debug: string;
  debug_index: number;
  debug_paused: boolean;
  layout: PanelLayout;
  viz_style: string;
  marquee_text: string;
  marquee_speed: number;
  game_speed: number;
  target_fps: number;
  actual_fps: number;
  target_zone: number | null;
  sleep_timer_remaining_secs: number | null;
  ble_connected: boolean;
  ble_scanning: boolean;
  ble_device_address: string | null;
  ble_device_name: string | null;
  ble_status: string;
  ble_discovered: BleDeviceInfo[];
}

export interface Profile {
  id: string;
  name: string;
  mode: string;
  brightness: number;
  color: RgbColor;
  /** Optional: omitted on built-in presets so hardware wiring isn't clobbered. */
  ledCount?: number;
  audioSensitivity?: number;
}

export interface GameSnapshot {
  game: string;
  lanes: (number | null)[][];
  cleared: number;
  flashing: boolean;
  clearing_rows: number[];
}

export const APP_VERSION = "0.3.0";

// Must match NUM_BANDS in src-tauri/src/audio.rs.
export const NUM_BANDS = 24;

export const DEFAULT_LAYOUT: PanelLayout = {
  lanes: 3,
  leds_per_lane: 13,
  first_index: 0,
  serpentine: false,
  bass_at_top: false,
};

export const INITIAL_STATE: AppStatePayload = {
  state_version: 0,
  connected: false,
  active_mode: "smart",
  brightness: 0.8,
  static_color: { r: 0, g: 210, b: 255 },
  current_color: { r: 0, g: 210, b: 255 },
  cpu_usage: 0,
  cpu_temp: null,
  active_app: "Desktop",
  is_coding_detected: false,
  is_gaming_detected: false,
  devices: [],
  led_count: 39,
  audio_bands: new Array(NUM_BANDS).fill(0),
  audio_sensitivity: 1.0,
  app_color: { r: 0, g: 210, b: 255 },
  debug: "off",
  debug_index: 0,
  debug_paused: false,
  layout: DEFAULT_LAYOUT,
  viz_style: "columns",
  marquee_text: "BETTERRGB",
  marquee_speed: 14,
  game_speed: 1.0,
  target_fps: 60,
  actual_fps: 0,
  target_zone: 1,
  sleep_timer_remaining_secs: null,
  ble_connected: false,
  ble_scanning: false,
  ble_device_address: null,
  ble_device_name: null,
  ble_status: "Idle",
  ble_discovered: [],
};

export const PRESET_COLORS: { name: string; hex: string; rgb: RgbColor }[] = [
  { name: "Cyber Cyan", hex: "#00d2ff", rgb: { r: 0, g: 210, b: 255 } },
  { name: "Neon Purple", hex: "#b026ff", rgb: { r: 176, g: 38, b: 255 } },
  { name: "Arctic Ice", hex: "#38bdf8", rgb: { r: 56, g: 189, b: 248 } },
  { name: "Matrix Emerald", hex: "#10b981", rgb: { r: 16, g: 185, b: 129 } },
  { name: "Tokyo Blaze", hex: "#f97316", rgb: { r: 249, g: 115, b: 22 } },
  { name: "Crimson Laser", hex: "#ef4444", rgb: { r: 239, g: 68, b: 68 } },
  { name: "Pure White", hex: "#ffffff", rgb: { r: 255, g: 255, b: 255 } },
];

export const BUILT_IN_PROFILES: Profile[] = [
  {
    id: "profile-cyber",
    name: "Cyber Matrix",
    mode: "rainbow",
    brightness: 0.9,
    color: { r: 0, g: 210, b: 255 },
  },
  {
    id: "profile-coding",
    name: "Late Night Code",
    mode: "coding",
    brightness: 0.35,
    color: { r: 10, g: 140, b: 240 },
  },
  {
    id: "profile-thermal",
    name: "Thermal Guard",
    mode: "thermal",
    brightness: 0.85,
    color: { r: 249, g: 115, b: 22 },
  },
  {
    id: "profile-audio",
    name: "Audio Rave",
    mode: "visualizer",
    brightness: 0.85,
    color: { r: 176, g: 38, b: 255 },
  },
];

export const MODES_LIST = [
  {
    id: "smart",
    name: "Smart Autonomous",
    description:
      "Auto-detects coding, gaming, music playback, and idle breathing dynamically.",
    icon: Sparkles,
    color: "rgba(0, 210, 255, 0.16)",
    glow: "#00d2ff",
  },
  {
    id: "appsync",
    name: "Adaptive App Glow",
    description:
      "Extracts brand colors directly from the foreground app and illuminates your PC.",
    icon: AppWindow,
    color: "rgba(0, 210, 255, 0.16)",
    glow: "#00d2ff",
  },
  {
    id: "coding",
    name: "Arctic Code Focus",
    description:
      "Deep, glare-free arctic focus tone dimmed to 35% to protect night vision.",
    icon: Code,
    color: "rgba(56, 189, 248, 0.16)",
    glow: "#38bdf8",
  },
  {
    id: "thermal",
    name: "Thermal Sentinel",
    description:
      "Direct real-time hardware temperature heat-mapping from Cool Cyan to Blazing Red.",
    icon: Flame,
    color: "rgba(249, 115, 22, 0.16)",
    glow: "#f97316",
  },
  {
    id: "visualizer",
    name: "WASAPI Visualizer",
    description:
      "Ripples live system audio beats & frequency bands across all connected fans.",
    icon: Volume2,
    color: "rgba(168, 85, 247, 0.16)",
    glow: "#a855f7",
  },
  {
    id: "rainbow",
    name: "Spectrum Wave",
    description:
      "Continuous ultra-smooth 360-degree rainbow stream across your ARGB headers.",
    icon: Radio,
    color: "rgba(16, 185, 129, 0.16)",
    glow: "#10b981",
  },
  {
    id: "breathing",
    name: "Circadian Pulse",
    description:
      "Gentle rhythmic fading breath cycle on your chosen custom accent color.",
    icon: Waves,
    color: "rgba(234, 179, 8, 0.16)",
    glow: "#eab308",
  },
  {
    id: "static",
    name: "Static Custom Accent",
    description:
      "Locks solid custom neon hue with near-zero CPU & USB traffic when idle.",
    icon: Palette,
    color: "rgba(255, 255, 255, 0.12)",
    glow: "#ffffff",
  },
  {
    id: "text",
    name: "Scrolling Message",
    description:
      "Marquee text scrolls up the panel in your accent colour. Configure in Debug.",
    icon: Type,
    color: "rgba(244, 114, 182, 0.16)",
    glow: "#f472b6",
  },
  {
    id: "snake",
    name: "Snake (Auto-Play)",
    description:
      "A self-playing snake game runs up the panel, hunting food and avoiding itself.",
    icon: Gamepad2,
    color: "rgba(34, 197, 94, 0.16)",
    glow: "#22c55e",
  },
  {
    id: "tetris",
    name: "Tetris (Auto-Play)",
    description:
      "A self-playing Tetris demo stacks tetrominoes and clears completed lines.",
    icon: Blocks,
    color: "rgba(56, 189, 248, 0.16)",
    glow: "#38bdf8",
  },
];

export const DEBUG_PATTERNS: {
  id: string;
  name: string;
  what: string;
  how: string;
}[] = [
  {
    id: "off",
    name: "Off",
    what: "Normal lighting output.",
    how: "Use this to leave test mode.",
  },
  {
    id: "all_white",
    name: "All White",
    what: "Lights every LED solid white.",
    how: "Count how many LEDs actually light up. Any dark gaps are dead, unsupported, or wired past the end of the strip.",
  },
  {
    id: "count",
    name: "Count Marker",
    what: "Repeats 10 red / 10 green / 10 blue / 10 white.",
    how: "Count the first red run, then multiply by the number of full colour groups. Sum the partial final group for the exact total.",
  },
  {
    id: "single",
    name: "Single LED",
    what: "Lights exactly one LED at the index you choose.",
    how: "Step through indices one at a time. If extra LEDs light at the same moment, they are wired in PARALLEL to that channel. Only one lighting means TRUE daisy-chain.",
  },
  {
    id: "snake",
    name: "Snake (Index Tracer)",
    what: "A pulse walks the strip one LED at a time, with a dim ruler every 10th LED.",
    how: "Use the LED number box to read or jump to a position. Type an index and the snake pins there, so you can confirm exactly which physical LED that index maps to.",
  },
  {
    id: "tens",
    name: "Ruler (every 10th)",
    what: "Lights every 10th LED bright, every 5th dim.",
    how: "A numbered ruler that survives losing your place while counting a long strip.",
  },
  {
    id: "halves",
    name: "Halves",
    what: "First half red, second half blue.",
    how: "If the two halves look reversed or interleaved on your hardware, the strip is mirrored between channels.",
  },
];

export const rgbToHex = (r: number, g: number, b: number): string =>
  "#" +
  [r, g, b]
    .map((x) => {
      const hex = Math.round(x).toString(16);
      return hex.length === 1 ? "0" + hex : hex;
    })
    .join("");

export const hexToRgb = (hex: string): RgbColor | null => {
  const result = /^#?([a-f\d]{2})([a-f\d]{2})([a-f\d]{2})$/i.exec(hex);
  return result
    ? {
        r: parseInt(result[1], 16),
        g: parseInt(result[2], 16),
        b: parseInt(result[3], 16),
      }
    : null;
};

export const formatSleepTimer = (secs: number | null): string | null => {
  if (secs === null) return null;
  const mins = Math.ceil(secs / 60);
  return mins >= 60
    ? `${Math.floor(mins / 60)}h ${mins % 60}m`
    : `${mins}m`;
};
