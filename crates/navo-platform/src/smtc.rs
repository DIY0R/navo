//! OS media controls via souvlaki, on a dedicated thread.
//!
//! * Windows: System Media Transport Controls (media keys, volume flyout,
//!   lock screen). SMTC needs an HWND, so the thread creates a hidden window
//!   and pumps its messages.
//! * macOS: `MPNowPlayingInfoCenter` + `MPRemoteCommandCenter` (media keys,
//!   Control Center, AirPods, the Touch Bar). No window; the commands arrive
//!   through the AppKit run loop that [`crate::run_on_main_thread`] keeps on
//!   the main thread.

use crate::keys::{Control, KeyQueue};
use crate::util::smtc_cover_url;
use navo_core::{NowPlaying, PlayState};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;

pub enum SmtcMsg {
    Update(Box<NowPlaying>),
    Shutdown,
}

fn to_control(e: MediaControlEvent) -> Control {
    match e {
        MediaControlEvent::Play => Control::Play,
        MediaControlEvent::Pause => Control::Pause,
        MediaControlEvent::Toggle => Control::Toggle,
        MediaControlEvent::Next => Control::Next,
        MediaControlEvent::Previous => Control::Previous,
        MediaControlEvent::Stop => Control::Stop,
        MediaControlEvent::Seek(SeekDirection::Forward) => Control::SeekForward,
        MediaControlEvent::Seek(SeekDirection::Backward) => Control::SeekBackward,
        MediaControlEvent::SeekBy(dir, by) => Control::SeekBy { forward: dir == SeekDirection::Forward, by },
        MediaControlEvent::SetPosition(MediaPosition(p)) => Control::SetPosition(p),
        _ => Control::Other,
    }
}

pub fn spawn(display_name: &'static str, keys: KeyQueue) -> Option<Sender<SmtcMsg>> {
    let (tx, rx) = mpsc::channel::<SmtcMsg>();
    let res = std::thread::Builder::new().name("navo-smtc".into()).spawn(move || {
        #[cfg(windows)]
        let window = match window::HiddenWindow::new() {
            Some(w) => w,
            None => {
                tracing::warn!("SMTC: cannot create hidden window");
                return;
            }
        };
        #[cfg(windows)]
        let hwnd = Some(window.hwnd());
        #[cfg(not(windows))]
        let hwnd = None;
        let config = PlatformConfig { display_name, dbus_name: "navo", hwnd };
        let mut controls = match MediaControls::new(config) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("SMTC unavailable: {e:?}");
                return;
            }
        };
        if let Err(e) = controls.attach(move |ev| keys.push_control(to_control(ev))) {
            tracing::warn!("SMTC attach failed: {e:?}");
            return;
        }
        tracing::info!("OS media controls ready");
        let mut last_meta: Option<(String, Option<std::path::PathBuf>)> = None;
        loop {
            // Windows: the hidden window's messages must be pumped between waits.
            // macOS: nothing to pump here, the main thread runs the loop.
            #[cfg(windows)]
            window::pump();
            let wait = if cfg!(windows) { Duration::from_millis(30) } else { Duration::from_secs(5) };
            match rx.recv_timeout(wait) {
                Ok(SmtcMsg::Update(np)) => apply(&mut controls, &np, &mut last_meta),
                Ok(SmtcMsg::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        let _ = controls.set_playback(MediaPlayback::Stopped);
        let _ = controls.detach();
        drop(controls);
        #[cfg(windows)]
        drop(window);
    });
    match res {
        Ok(_) => Some(tx),
        Err(e) => {
            tracing::warn!("cannot start SMTC thread: {e}");
            None
        }
    }
}

fn apply(
    controls: &mut MediaControls,
    np: &NowPlaying,
    last: &mut Option<(String, Option<std::path::PathBuf>)>,
) {
    let Some(track) = np.track.as_ref() else {
        if last.take().is_some() {
            let _ = controls.set_metadata(MediaMetadata::default());
        }
        let _ = controls.set_playback(MediaPlayback::Stopped);
        return;
    };
    let key = (track.key(), np.cover_path.clone());
    if last.as_ref() != Some(&key) {
        let title = track.full_title();
        let artist = track.artist_line();
        let cover = np.cover_path.as_deref().and_then(smtc_cover_url);
        let meta = MediaMetadata {
            title: Some(&title),
            artist: Some(&artist),
            album: track.album.as_ref().map(|a| a.title.as_str()),
            cover_url: cover.as_deref(),
            duration: (track.duration_ms > 0).then(|| track.duration()),
        };
        if let Err(e) = controls.set_metadata(meta) {
            tracing::debug!("SMTC metadata failed: {e:?}");
        }
        *last = Some(key);
    }
    let progress = Some(MediaPosition(np.position));
    let playback = match np.state {
        PlayState::Playing | PlayState::Loading => MediaPlayback::Playing { progress },
        PlayState::Paused => MediaPlayback::Paused { progress },
        PlayState::Stopped => MediaPlayback::Stopped,
    };
    if let Err(e) = controls.set_playback(playback) {
        tracing::debug!("SMTC playback state failed: {e:?}");
    }
}

#[cfg(windows)]
mod window {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
        RegisterClassExW, TranslateMessage, WNDCLASSEXW,
    };

    pub struct HiddenWindow(HWND);

    unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        // SAFETY: forwarding the arguments Windows gave us.
        unsafe { DefWindowProcW(hwnd, msg, w, l) }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    impl HiddenWindow {
        pub fn new() -> Option<Self> {
            let class = wide("navo-smtc-window");
            // SAFETY: plain Win32 calls with valid, NUL-terminated strings that
            // outlive the calls; the class may already exist (second engine).
            unsafe {
                let instance = GetModuleHandleW(std::ptr::null());
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: 0,
                    lpfnWndProc: Some(wnd_proc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: instance,
                    hIcon: std::ptr::null_mut(),
                    hCursor: std::ptr::null_mut(),
                    hbrBackground: std::ptr::null_mut(),
                    lpszMenuName: std::ptr::null(),
                    lpszClassName: class.as_ptr(),
                    hIconSm: std::ptr::null_mut(),
                };
                RegisterClassExW(&wc);
                let title = wide("navo");
                let hwnd = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    title.as_ptr(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    instance,
                    std::ptr::null(),
                );
                (!hwnd.is_null()).then_some(Self(hwnd))
            }
        }

        pub fn hwnd(&self) -> *mut c_void {
            self.0
        }
    }

    impl Drop for HiddenWindow {
        fn drop(&mut self) {
            // SAFETY: the window was created on this thread and is destroyed once.
            unsafe {
                DestroyWindow(self.0);
            }
        }
    }

    /// Dispatch all pending messages of this thread.
    pub fn pump() {
        // SAFETY: standard message loop on the thread that owns the window.
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}
