use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rustfft::{num_complex::Complex, FftPlanner};
use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
    Arc, Condvar, Mutex,
};
use std::time::{Duration, Instant};

/// FFT window size. 4096 gives ~11.7 Hz resolution at 48 kHz, cleanly separating
/// adjacent bass bands down to 50 Hz without aliasing two bars onto the same bin.
const FFT_SIZE: usize = 4096;

/// Power-of-two lock-free SPSC ring buffer capacity (>= 2 * FFT_SIZE).
const RING_CAP: usize = 8192;
const RING_MASK: usize = RING_CAP - 1;

/// Number of log-spaced visualizer bands. Must stay in sync with the frontend.
pub const NUM_BANDS: usize = 24;

const F_MIN: f32 = 50.0;
const F_MAX: f32 = 10_000.0;
const TILT_DB_PER_OCTAVE: f32 = 3.0;
const DYNAMIC_RANGE_DB: f32 = 42.0;
const HEADROOM_DB: f32 = 10.0;
const AGC_RELEASE_DB_PER_SEC: f32 = 8.0;
const GATE_MAG: f32 = 0.0006;

/// Lock-free single-producer / single-consumer ring buffer for WASAPI loopback audio.
/// The real-time audio callback never acquires a mutex and never allocates or shifts memory.
struct AudioRingBuffer {
    samples: Box<[AtomicU32; RING_CAP]>,
    write_pos: AtomicUsize,
}

impl AudioRingBuffer {
    fn new() -> Self {
        let mut vec = Vec::with_capacity(RING_CAP);
        for _ in 0..RING_CAP {
            vec.push(AtomicU32::new(0));
        }
        let samples: Box<[AtomicU32; RING_CAP]> = vec
            .into_boxed_slice()
            .try_into()
            .expect("ring buffer length matches RING_CAP");
        Self {
            samples,
            write_pos: AtomicUsize::new(0),
        }
    }

    #[inline]
    fn push(&self, sample: f32) {
        let pos = self.write_pos.load(Ordering::Relaxed);
        self.samples[pos & RING_MASK].store(sample.to_bits(), Ordering::Relaxed);
        self.write_pos.store(pos.wrapping_add(1), Ordering::Release);
    }

    /// Copy the most recent `dst.len()` samples into `dst`. Returns `false` if fewer
    /// than `dst.len()` samples have been written since startup.
    fn read_latest(&self, dst: &mut [f32]) -> bool {
        let end = self.write_pos.load(Ordering::Acquire);
        if end < dst.len() {
            return false;
        }
        let start = end - dst.len();
        for (i, slot) in dst.iter_mut().enumerate() {
            let bits = self.samples[(start + i) & RING_MASK].load(Ordering::Relaxed);
            *slot = f32::from_bits(bits);
        }
        true
    }
}

struct BandTable {
    edges: [(usize, usize); NUM_BANDS],
    tilt_db: [f32; NUM_BANDS],
}

impl BandTable {
    fn new(sample_rate: f32) -> Self {
        let bin_hz = (sample_rate / FFT_SIZE as f32).max(1.0);
        let nyquist_bin = FFT_SIZE / 2;
        let ratio = (F_MAX / F_MIN).powf(1.0 / NUM_BANDS as f32);
        let octaves_per_band = (F_MAX / F_MIN).log2() / NUM_BANDS as f32;

        let mut edges = [(1usize, 2usize); NUM_BANDS];
        let mut tilt_db = [0.0f32; NUM_BANDS];
        let mut f = F_MIN;

        for i in 0..NUM_BANDS {
            let f_next = f * ratio;
            let start = ((f / bin_hz).round() as usize).clamp(1, nyquist_bin - 1);
            let end = ((f_next / bin_hz).round() as usize)
                .max(start + 1)
                .min(nyquist_bin);
            edges[i] = (start, end);
            tilt_db[i] = i as f32 * octaves_per_band * TILT_DB_PER_OCTAVE;
            f = f_next;
        }

        Self { edges, tilt_db }
    }
}

#[derive(Clone)]
pub struct AudioVisualizer {
    pub energy: Arc<Mutex<[f32; NUM_BANDS]>>,
    pub sensitivity: Arc<AtomicU32>, // Percentage: 100 = 1.0x
    target_fps: Arc<AtomicU32>,
    running: Arc<AtomicBool>,
    stop_signal: Arc<(Mutex<bool>, Condvar)>,
    handle: Arc<Mutex<Option<std::thread::JoinHandle<()>>>>,
}

impl AudioVisualizer {
    pub fn new() -> Self {
        Self {
            energy: Arc::new(Mutex::new([0.0f32; NUM_BANDS])),
            sensitivity: Arc::new(AtomicU32::new(100)),
            target_fps: Arc::new(AtomicU32::new(60)),
            running: Arc::new(AtomicBool::new(false)),
            stop_signal: Arc::new((Mutex::new(false), Condvar::new())),
            handle: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_target_fps(&self, fps: u32) {
        // Cap FFT cadence at 60 Hz (16.6 ms latency): smooth for 60/120 FPS LEDs without wasted CPU.
        let clamped = fps.clamp(30, 60);
        self.target_fps.store(clamped, Ordering::Relaxed);
    }

    pub fn start(&self) {
        let mut slot = self.handle.lock().unwrap();
        if let Some(prev) = slot.take() {
            self.signal_stop();
            let _ = prev.join();
        }
        if let Ok(mut stopped) = self.stop_signal.0.lock() {
            *stopped = false;
        }
        self.running.store(true, Ordering::SeqCst);

        let energy = Arc::clone(&self.energy);
        let sensitivity = Arc::clone(&self.sensitivity);
        let target_fps = Arc::clone(&self.target_fps);
        let running = Arc::clone(&self.running);
        let stop_signal = Arc::clone(&self.stop_signal);

        *slot = Some(std::thread::spawn(move || {
            capture_loop(energy, sensitivity, target_fps, running, stop_signal);
        }));
    }

    fn signal_stop(&self) {
        self.running.store(false, Ordering::SeqCst);
        if let Ok(mut stopped) = self.stop_signal.0.lock() {
            *stopped = true;
            self.stop_signal.1.notify_all();
        }
    }

    pub fn stop(&self) {
        let mut slot = self.handle.lock().unwrap();
        self.signal_stop();
        if let Some(handle) = slot.take() {
            let _ = handle.join();
        }
        if let Ok(mut eng) = self.energy.lock() {
            eng.fill(0.0);
        }
    }

    pub fn set_needed(&self, needed: bool) {
        let mut slot = self.handle.lock().unwrap();
        if slot.as_ref().is_some_and(|h| h.is_finished()) {
            let _ = slot.take();
        }

        let running = slot.is_some();
        if needed == running {
            return;
        }
        drop(slot);

        if needed {
            self.start();
        } else {
            self.stop();
        }
    }

    pub fn get_bands(&self) -> Vec<f32> {
        if let Ok(b) = self.energy.lock() {
            b.to_vec()
        } else {
            vec![0.0f32; NUM_BANDS]
        }
    }

    /// Zero-allocation copy of current band levels into an existing buffer.
    pub fn read_bands_into(&self, dst: &mut Vec<f32>) {
        dst.resize(NUM_BANDS, 0.0);
        if let Ok(b) = self.energy.lock() {
            dst.copy_from_slice(&*b);
        }
    }

    pub fn set_sensitivity(&self, sens: f32) {
        let pct = (sens.clamp(0.1, 5.0) * 100.0).round() as u32;
        self.sensitivity.store(pct, Ordering::Relaxed);
    }

    pub fn get_sensitivity(&self) -> f32 {
        self.sensitivity.load(Ordering::Relaxed) as f32 / 100.0
    }
}

fn open_loopback_stream(
    host: &cpal::Host,
    ring: &Arc<AudioRingBuffer>,
) -> Option<(cpal::Stream, f32, String)> {
    let device = host.default_output_device()?;
    let dev_name = device.name().unwrap_or_default();
    let config = match device.default_output_config() {
        Ok(c) => c,
        Err(e) => {
            log::warn!("Failed to query default output config: {}", e);
            return None;
        }
    };

    let channels = config.channels().max(1) as usize;
    let sample_rate = config.sample_rate().0 as f32;
    let ring_f32 = Arc::clone(ring);
    let ring_i16 = Arc::clone(ring);
    let ring_u16 = Arc::clone(ring);

    let err_fn = |err| log::error!("Audio loopback stream error: {}", err);

    let stream_result = match config.sample_format() {
        cpal::SampleFormat::F32 => device.build_input_stream(
            &config.into(),
            move |data: &[f32], _: &_| {
                let inv_ch = 1.0 / channels as f32;
                for frame in data.chunks_exact(channels) {
                    let mono = frame.iter().sum::<f32>() * inv_ch;
                    ring_f32.push(mono);
                }
            },
            err_fn,
            None,
        ),
        cpal::SampleFormat::I16 => device.build_input_stream(
            &config.into(),
            move |data: &[i16], _: &_| {
                let scale = 1.0 / (32768.0 * channels as f32);
                for frame in data.chunks_exact(channels) {
                    let mono = frame.iter().map(|&s| s as f32).sum::<f32>() * scale;
                    ring_i16.push(mono);
                }
            },
            err_fn,
            None,
        ),
        cpal::SampleFormat::U16 => device.build_input_stream(
            &config.into(),
            move |data: &[u16], _: &_| {
                let scale = 1.0 / (32768.0 * channels as f32);
                for frame in data.chunks_exact(channels) {
                    let mono = frame.iter().map(|&s| s as f32 - 32768.0).sum::<f32>() * scale;
                    ring_u16.push(mono);
                }
            },
            err_fn,
            None,
        ),
        other => {
            log::warn!("Unsupported audio sample format: {:?}", other);
            return None;
        }
    };

    match stream_result {
        Ok(s) => {
            if let Err(e) = s.play() {
                log::error!("Error starting audio stream: {}", e);
                return None;
            }
            Some((s, sample_rate, dev_name))
        }
        Err(e) => {
            log::warn!("Could not build loopback input stream: {}", e);
            None
        }
    }
}

fn capture_loop(
    energy_clone: Arc<Mutex<[f32; NUM_BANDS]>>,
    sensitivity_clone: Arc<AtomicU32>,
    target_fps_clone: Arc<AtomicU32>,
    running_clone: Arc<AtomicBool>,
    stop_signal: Arc<(Mutex<bool>, Condvar)>,
) {
    let host = cpal::default_host();
    let ring = Arc::new(AudioRingBuffer::new());

    let Some((mut _stream, mut sample_rate, mut active_device_name)) =
        open_loopback_stream(&host, &ring)
    else {
        log::warn!("No default audio output device available for loopback capture");
        return;
    };

    let mut planner = FftPlanner::new();
    let fft = planner.plan_fft_forward(FFT_SIZE);
    let mut bands_table = BandTable::new(sample_rate);

    let mut samples: Vec<f32> = vec![0.0; FFT_SIZE];
    let mut input: Vec<Complex<f32>> = vec![Complex::new(0.0, 0.0); FFT_SIZE];
    let mut fft_scratch: Vec<Complex<f32>> =
        vec![Complex::new(0.0, 0.0); fft.get_inplace_scratch_len()];
    let window: Vec<f32> = (0..FFT_SIZE)
        .map(|i| 0.5 * (1.0 - (2.0 * std::f32::consts::PI * i as f32 / FFT_SIZE as f32).cos()))
        .collect();

    let mut raw_db = [-120.0f32; NUM_BANDS];
    let mut gain_ref_db = -40.0f32;
    let mut frame_started = Instant::now();
    let mut last_device_check = Instant::now();
    let norm_factor = FFT_SIZE as f32 / 4.0;

    while running_clone.load(Ordering::Relaxed) {
        let fps = target_fps_clone.load(Ordering::Relaxed).clamp(30, 60);
        let sleep_dur = Duration::from_micros(1_000_000 / fps as u64);

        // Interruptible wait: wakes immediately on `stop()`.
        if let Ok(guard) = stop_signal.0.lock() {
            if *guard {
                break;
            }
            let _ = stop_signal.1.wait_timeout(guard, sleep_dur);
        }
        if !running_clone.load(Ordering::Relaxed) {
            break;
        }

        // Detect default Windows audio output switches (e.g., Speakers -> Headphones) every 2s.
        if last_device_check.elapsed() >= Duration::from_secs(2) {
            last_device_check = Instant::now();
            if let Some(cur_dev) = host.default_output_device() {
                let cur_name = cur_dev.name().unwrap_or_default();
                if !cur_name.is_empty() && cur_name != active_device_name {
                    log::info!(
                        "Default audio output changed ('{}' -> '{}'), rebuilding loopback stream",
                        active_device_name,
                        cur_name
                    );
                    if let Some((new_stream, new_rate, new_name)) =
                        open_loopback_stream(&host, &ring)
                    {
                        _stream = new_stream;
                        sample_rate = new_rate;
                        active_device_name = new_name;
                        bands_table = BandTable::new(sample_rate);
                    }
                }
            }
        }

        if !ring.read_latest(&mut samples) {
            continue;
        }

        let dt = frame_started.elapsed().as_secs_f32().clamp(0.001, 0.1);
        frame_started = Instant::now();

        let mut frame_peak = 0.0f32;
        for ((&s, &w), dst) in samples.iter().zip(window.iter()).zip(input.iter_mut()) {
            let v = s * w;
            let a = v.abs();
            if a > frame_peak {
                frame_peak = a;
            }
            *dst = Complex::new(v, 0.0);
        }

        // Zero-allocation in-place FFT.
        fft.process_with_scratch(&mut input, &mut fft_scratch);

        let sens = (sensitivity_clone.load(Ordering::Relaxed) as f32 / 100.0).clamp(0.1, 5.0);
        let half = input.len() / 2;

        for (idx, &(start, end)) in bands_table.edges.iter().enumerate() {
            let hi = end.min(half);
            let slice = &input[start.min(hi)..hi];
            let sum: f32 = slice.iter().map(|c| c.norm()).sum();
            let count = slice.len().max(1) as f32;
            let mag = sum / count;

            let db = 20.0 * (mag / norm_factor).max(1e-7).log10();
            raw_db[idx] = db + bands_table.tilt_db[idx];
        }

        let loudest = raw_db.iter().copied().fold(-120.0f32, f32::max);
        if loudest > gain_ref_db {
            gain_ref_db = loudest;
        } else {
            gain_ref_db = (gain_ref_db - AGC_RELEASE_DB_PER_SEC * dt).max(loudest);
        }
        let floor_db = gain_ref_db - DYNAMIC_RANGE_DB + HEADROOM_DB;
        let is_silent = frame_peak < GATE_MAG;
        let release_factor = 0.72f32.powf(dt / 0.033);

        if let Ok(mut eng) = energy_clone.lock() {
            for i in 0..NUM_BANDS {
                let target = if is_silent {
                    0.0
                } else {
                    let normalized = ((raw_db[i] - floor_db) / DYNAMIC_RANGE_DB).clamp(0.0, 1.0);
                    (normalized * sens).clamp(0.0, 1.0)
                };
                if target >= eng[i] {
                    eng[i] = target;
                } else {
                    eng[i] = target + (eng[i] - target) * release_factor;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn band_table_has_unique_low_frequency_bins_at_48khz() {
        let table = BandTable::new(48_000.0);
        // With FFT_SIZE=4096 (11.7 Hz/bin), adjacent bass bands should advance instead of
        // collapsing onto the exact same bin pair.
        assert_ne!(table.edges[0], table.edges[1]);
        assert_ne!(table.edges[1], table.edges[2]);
    }

    #[test]
    fn ring_buffer_reads_most_recent_samples_in_order() {
        let ring = AudioRingBuffer::new();
        for i in 0..(RING_CAP + 500) {
            ring.push(i as f32);
        }
        let mut out = vec![0.0f32; 64];
        assert!(ring.read_latest(&mut out));
        let expected_start = (RING_CAP + 500 - 64) as f32;
        assert_eq!(out[0], expected_start);
        assert_eq!(out[63], (RING_CAP + 500 - 1) as f32);
    }

    #[test]
    fn test_audio_loopback() {
        let viz = AudioVisualizer::new();
        viz.start();
        std::thread::sleep(std::time::Duration::from_millis(120));
        let bands = viz.get_bands();
        assert_eq!(bands.len(), NUM_BANDS);
        let t0 = Instant::now();
        viz.stop();
        assert!(
            t0.elapsed() < Duration::from_millis(200),
            "stop() should wake the capture thread promptly"
        );
    }
}
