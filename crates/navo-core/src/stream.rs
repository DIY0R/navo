//! Progressive in-memory download buffer.
//!
//! A downloader task writes bytes into a [`BufferWriter`]; the decoder reads
//! them through a [`BufferReader`] (`Read + Seek`). Reads past the downloaded
//! part block until the bytes arrive, the download finishes, or it stalls.
//! Dropping the reader tells the writer to stop downloading.

use crate::player::MediaReader;
use crate::tr;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// A read fails if no new bytes arrive for this long.
pub const STALL_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Default)]
struct State {
    data: Vec<u8>,
    total: Option<u64>,
    done: bool,
    error: Option<String>,
    reader_gone: bool,
}

struct Shared {
    state: Mutex<State>,
    cond: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Create a connected writer/reader pair. `total` is the expected size if known.
pub fn progressive(total: Option<u64>) -> (BufferWriter, BufferReader) {
    let mut state = State { total, ..State::default() };
    if let Some(t) = total {
        state.data.reserve(t.min(256 * 1024 * 1024) as usize);
    }
    let shared = Arc::new(Shared { state: Mutex::new(state), cond: Condvar::new() });
    (BufferWriter { shared: shared.clone() }, BufferReader { shared, pos: 0 })
}

/// Producer side. Dropping it without [`BufferWriter::finish`] marks the
/// download as failed so readers don't hang.
pub struct BufferWriter {
    shared: Arc<Shared>,
}

impl BufferWriter {
    /// Append bytes. Returns `false` when the reader is gone – stop downloading.
    pub fn write(&self, bytes: &[u8]) -> bool {
        let mut st = self.shared.lock();
        if st.reader_gone {
            return false;
        }
        st.data.extend_from_slice(bytes);
        drop(st);
        self.shared.cond.notify_all();
        true
    }
    pub fn set_total(&self, total: u64) {
        self.shared.lock().total = Some(total);
        self.shared.cond.notify_all();
    }
    /// Download completed successfully.
    pub fn finish(&self) {
        let mut st = self.shared.lock();
        st.done = true;
        if st.total.is_none() {
            st.total = Some(st.data.len() as u64);
        }
        drop(st);
        self.shared.cond.notify_all();
    }
    /// Download failed; readers get this error once they reach the end of the data.
    pub fn fail(&self, err: impl Into<String>) {
        let mut st = self.shared.lock();
        st.error = Some(err.into());
        st.done = true;
        drop(st);
        self.shared.cond.notify_all();
    }
    pub fn is_abandoned(&self) -> bool {
        self.shared.lock().reader_gone
    }
    /// Bytes written so far.
    pub fn len(&self) -> u64 {
        self.shared.lock().data.len() as u64
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Drop for BufferWriter {
    fn drop(&mut self) {
        let mut st = self.shared.lock();
        if !st.done {
            st.done = true;
            st.error.get_or_insert_with(|| {
                tr!("загрузка прервана", "download interrupted", "yuklaş uzildi").to_string()
            });
            drop(st);
            self.shared.cond.notify_all();
        }
    }
}

/// Consumer side: blocking `Read + Seek` over the downloaded bytes.
pub struct BufferReader {
    shared: Arc<Shared>,
    pos: u64,
}

impl BufferReader {
    pub fn downloaded(&self) -> u64 {
        self.shared.lock().data.len() as u64
    }
    pub fn total(&self) -> Option<u64> {
        self.shared.lock().total
    }
    pub fn is_complete(&self) -> bool {
        let st = self.shared.lock();
        st.done && st.error.is_none()
    }
    /// Block until at least `bytes` are downloaded (or the download ends).
    /// Returns false on timeout or error.
    pub fn wait_for(&self, bytes: u64, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut st = self.shared.lock();
        loop {
            if st.data.len() as u64 >= bytes || (st.done && st.error.is_none()) {
                return true;
            }
            if st.error.is_some() {
                return false;
            }
            let now = Instant::now();
            if now >= deadline {
                return false;
            }
            st = self.shared.cond.wait_timeout(st, deadline - now).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
}

impl Read for BufferReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let mut st = self.shared.lock();
        let mut last_len = st.data.len();
        let mut last_progress = Instant::now();
        loop {
            let len = st.data.len() as u64;
            if self.pos < len {
                let start = self.pos as usize;
                let n = buf.len().min(st.data.len() - start);
                buf[..n].copy_from_slice(&st.data[start..start + n]);
                self.pos += n as u64;
                return Ok(n);
            }
            if let Some(e) = &st.error {
                return Err(io::Error::other(e.clone()));
            }
            if st.done {
                return Ok(0);
            }
            if st.data.len() != last_len {
                last_len = st.data.len();
                last_progress = Instant::now();
            } else if last_progress.elapsed() >= STALL_TIMEOUT {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    tr!("загрузка зависла", "download stalled", "yuklaş qotib qoldi"),
                ));
            }
            st = self
                .shared
                .cond
                .wait_timeout(st, Duration::from_millis(500))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
}

impl Seek for BufferReader {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let target: i128 = match from {
            SeekFrom::Start(n) => n as i128,
            SeekFrom::Current(d) => self.pos as i128 + d as i128,
            SeekFrom::End(d) => {
                let mut st = self.shared.lock();
                let total = loop {
                    if let Some(t) = st.total {
                        break t;
                    }
                    if st.done {
                        break st.data.len() as u64;
                    }
                    st = self
                        .shared
                        .cond
                        .wait_timeout(st, Duration::from_millis(500))
                        .unwrap_or_else(|e| e.into_inner())
                        .0;
                };
                total as i128 + d as i128
            }
        };
        if target < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "seek before start"));
        }
        self.pos = target as u64;
        Ok(self.pos)
    }
}

impl MediaReader for BufferReader {
    fn byte_len(&self) -> Option<u64> {
        self.total()
    }
    fn buffered_fraction(&self) -> Option<f32> {
        let st = self.shared.lock();
        if st.done && st.error.is_none() {
            return Some(1.0);
        }
        st.total.filter(|t| *t > 0).map(|t| (st.data.len() as f64 / t as f64).min(1.0) as f32)
    }
}

impl Drop for BufferReader {
    fn drop(&mut self) {
        self.shared.lock().reader_gone = true;
        self.shared.cond.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn reads_while_downloading() {
        let (w, mut r) = progressive(Some(10));
        let h = thread::spawn(move || {
            for chunk in [b"hello".as_slice(), b"world".as_slice()] {
                thread::sleep(Duration::from_millis(20));
                assert!(w.write(chunk));
            }
            w.finish();
        });
        let mut out = Vec::new();
        r.read_to_end(&mut out).unwrap();
        h.join().unwrap();
        assert_eq!(out, b"helloworld");
        assert_eq!(r.buffered_fraction(), Some(1.0));
    }

    #[test]
    fn seek_and_end() {
        let (w, mut r) = progressive(None);
        w.write(b"0123456789");
        w.finish();
        assert_eq!(r.seek(SeekFrom::End(-3)).unwrap(), 7);
        let mut b = [0u8; 8];
        let n = r.read(&mut b).unwrap();
        assert_eq!(&b[..n], b"789");
        r.seek(SeekFrom::Start(2)).unwrap();
        r.seek(SeekFrom::Current(1)).unwrap();
        let n = r.read(&mut b[..2]).unwrap();
        assert_eq!(&b[..n], b"34");
        assert!(r.seek(SeekFrom::Current(-100)).is_err());
    }

    #[test]
    fn writer_drop_fails_reader() {
        let (w, mut r) = progressive(None);
        w.write(b"ab");
        drop(w);
        let mut out = Vec::new();
        assert!(r.read_to_end(&mut out).is_err());
        assert_eq!(out, b"ab");
    }

    #[test]
    fn reader_drop_stops_writer() {
        let (w, r) = progressive(None);
        drop(r);
        assert!(!w.write(b"x"));
        assert!(w.is_abandoned());
    }
}
