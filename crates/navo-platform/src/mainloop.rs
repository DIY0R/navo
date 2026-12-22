//! macOS: the process's main thread has to run an AppKit event loop for
//! `MPRemoteCommandCenter` to deliver media-key / Control Center commands
//! (they arrive on the main dispatch queue, and MediaRemote only talks to
//! processes that look like applications). navo's own work — tokio, the TUI,
//! the audio engine — does not care which thread it runs on, so
//! [`run_on_main_thread`] moves it to a second thread and keeps the main one
//! for the loop.
//!
//! The application is created with the *accessory* activation policy: no Dock
//! icon, no menu bar, no Cmd-Tab entry. Nothing else of AppKit is used.
//!
//! On other platforms, and on macOS when media keys are off or there is no
//! window server (SSH), `f` simply runs on the calling thread.

/// Run `f`, on macOS with `want_app_loop` on a second thread while the main
/// thread pumps the AppKit run loop until `f` returns.
pub fn run_on_main_thread<T, F>(want_app_loop: bool, f: F) -> T
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    #[cfg(target_os = "macos")]
    if want_app_loop && imp::gui_session() {
        return imp::run(f);
    }
    let _ = want_app_loop;
    f()
}

#[cfg(target_os = "macos")]
mod imp {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
    use objc2_core_foundation::{CFRunLoop, kCFRunLoopDefaultMode};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::time::Duration;

    /// Is there a window server to talk to? Over SSH AppKit cannot connect
    /// and would abort the process, so the loop is skipped.
    pub fn gui_session() -> bool {
        std::env::var_os("SSH_TTY").is_none() && std::env::var_os("SSH_CONNECTION").is_none()
    }

    pub fn run<T, F>(f: F) -> T
    where
        T: Send + 'static,
        F: FnOnce() -> T + Send + 'static,
    {
        let Some(mtm) = MainThreadMarker::new() else {
            // not the main thread (tests): nothing to pump, run inline
            return f();
        };
        let done = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel::<T>();
        let worker_done = done.clone();
        let spawned = std::thread::Builder::new().name("navo-app".into()).spawn(move || {
            let out = f();
            let _ = tx.send(out);
            worker_done.store(true, Ordering::Release);
        });
        let handle = match spawned {
            Ok(h) => h,
            Err(e) => {
                // The closure was moved into the failed spawn; nothing to run.
                // This does not happen in practice (thread creation at start-up).
                panic!("cannot start the application thread: {e}");
            }
        };

        // An application object with the accessory policy: no Dock icon.
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        app.finishLaunching();
        tracing::debug!("AppKit run loop started on the main thread");

        // Pump the main run loop (which also drains the main dispatch queue)
        // in short slices until the app thread is done. `run_in_mode` returns
        // early when the mode has no sources yet, hence the small sleep.
        // SAFETY: reading a CoreFoundation constant.
        let mode = unsafe { kCFRunLoopDefaultMode };
        while !done.load(Ordering::Acquire) {
            let res = CFRunLoop::run_in_mode(mode, 0.25, false);
            // kCFRunLoopRunFinished = 1: no sources or timers in this mode
            if res.0 == 1 {
                std::thread::sleep(Duration::from_millis(25));
            }
        }
        if let Err(payload) = handle.join() {
            // the app thread panicked: the hook has already reported it
            std::panic::resume_unwind(payload);
        }
        match rx.recv() {
            Ok(t) => t,
            Err(_) => panic!("the application thread ended without a result"),
        }
    }
}
