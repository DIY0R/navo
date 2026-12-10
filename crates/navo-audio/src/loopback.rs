//! Visualizer input for external players (Spotify): WASAPI process-loopback
//! capture of the player's process tree on Windows 10 build 20348+.
//! Elsewhere (or on failure) the visualizer gets zeros.

use crate::spectrum::SampleTap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Running capture; dropping it stops the capture thread.
pub struct Loopback {
    stop: Arc<AtomicBool>,
    pub tap: Arc<SampleTap>,
}

impl Drop for Loopback {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

impl Loopback {
    /// Start capturing the audio of `pid` and its children.
    pub fn start(pid: u32) -> Option<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let tap = SampleTap::new(CAPTURE_RATE);
        imp::spawn(pid, stop.clone(), tap.clone())?;
        Some(Self { stop, tap })
    }
}

const CAPTURE_RATE: u32 = 48_000;

#[cfg(windows)]
mod imp {
    use super::*;
    use std::collections::VecDeque;
    use wasapi::{AudioClient, Direction, SampleType, StreamMode, WaveFormat, initialize_mta};

    pub fn spawn(pid: u32, stop: Arc<AtomicBool>, tap: Arc<SampleTap>) -> Option<()> {
        std::thread::Builder::new()
            .name("navo-loopback".into())
            .spawn(move || {
                if let Err(e) = capture(pid, &stop, &tap) {
                    tracing::warn!(pid, "process loopback capture unavailable: {e}");
                }
                tap.clear();
            })
            .ok()
            .map(|_| ())
    }

    fn capture(pid: u32, stop: &AtomicBool, tap: &SampleTap) -> Result<(), String> {
        let _ = initialize_mta();
        let format = WaveFormat::new(32, 32, SampleType::Float, CAPTURE_RATE as usize, 2, None);
        let block = format.get_blockalign() as usize;
        let mut client =
            AudioClient::new_application_loopback_client(pid, true).map_err(|e| e.to_string())?;
        let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 };
        client.initialize_client(&format, Direction::Capture, mode, None).map_err(|e| e.to_string())?;
        let event = client.set_get_eventhandle().map_err(|e| e.to_string())?;
        let capture = client.get_audiocaptureclient().map_err(|e| e.to_string())?;
        client.start_stream().map_err(|e| e.to_string())?;
        tracing::info!(pid, "process loopback capture started");
        let mut queue: VecDeque<u8> = VecDeque::new();
        while !stop.load(Ordering::Acquire) {
            if event.wait_for_event(200).is_err() {
                // Timeouts are normal while the player is silent.
                continue;
            }
            loop {
                match capture.get_next_packet_size() {
                    Ok(Some(n)) if n > 0 => {
                        if let Err(e) = capture.read_from_device_to_deque(&mut queue) {
                            return Err(e.to_string());
                        }
                    }
                    Ok(_) => break,
                    Err(e) => return Err(e.to_string()),
                }
            }
            while queue.len() >= block {
                let mut frame = [0u8; 8];
                for b in frame.iter_mut() {
                    *b = queue.pop_front().unwrap_or(0);
                }
                let l = f32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]);
                let r = f32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]);
                tap.push((l + r) * 0.5);
            }
        }
        let _ = client.stop_stream();
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn spawn(_pid: u32, _stop: Arc<AtomicBool>, _tap: Arc<SampleTap>) -> Option<()> {
        None
    }
}
