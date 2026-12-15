//! Waking the page for its next reminder (PRD §9). WebKit runs a hidden page's timers most of a minute late,
//! and a page on another system may wait a minute, so the page names the time and this side calls it then.

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::AppHandle;

use crate::{lock, tell_page};

/// The longest sleep between looks at the clock, which may jump: the computer sleeps, or someone sets it.
const LOOK: Duration = Duration::from_secs(20);

/// The next time to wake the page, shared with the thread that watches the clock.
pub struct Wake(Arc<(Mutex<Option<SystemTime>>, Condvar)>);

impl Wake {
    pub fn start(app: AppHandle) -> Self {
        #[cfg(target_os = "macos")]
        stay_awake();
        Self::calling(move || tell_page(&app, "wake()"))
    }

    fn calling(wake: impl Fn() + Send + 'static) -> Self {
        let shared = Arc::new((Mutex::new(None), Condvar::new()));
        let watched = shared.clone();
        std::thread::spawn(move || {
            let (next, changed) = &*watched;
            let mut at = lock(next);
            loop {
                let wait =
                    at.map_or(LOOK, |t: SystemTime| t.duration_since(SystemTime::now()).unwrap_or_default());
                if at.is_some() && wait.is_zero() {
                    *at = None;
                    drop(at);
                    wake();
                    at = lock(next);
                    continue;
                }
                at = changed
                    .wait_timeout(at, wait.min(LOOK))
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .0;
            }
        });
        Self(shared)
    }

    /// Wakes the page at `time`, in milliseconds since 1970, in place of the time given before.
    pub fn at(&self, time: f64) {
        let since = Duration::try_from_secs_f64(time / 1000.0).unwrap_or_default();
        *lock(&self.0.0) = UNIX_EPOCH.checked_add(since);
        self.0.1.notify_one();
    }
}

/// Keeps macOS from putting the app to sleep (App Nap) while its window is closed, which makes this clock late too. The
/// computer itself may still sleep.
#[cfg(target_os = "macos")]
fn stay_awake() {
    use objc2_foundation::{NSActivityOptions, NSProcessInfo, ns_string};
    let activity = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
        ns_string!("Reminders ring on time"),
    );
    // It lasts until the app quits.
    std::mem::forget(activity);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn wakes_once_at_the_last_time_given() {
        let (sender, woken) = channel();
        let wake = Wake::calling(move || {
            let _ = sender.send(SystemTime::now());
        });
        let now = SystemTime::now();
        let ms = |t: SystemTime| t.duration_since(UNIX_EPOCH).unwrap().as_secs_f64() * 1000.0;
        wake.at(ms(now + Duration::from_secs(3600)));
        wake.at(ms(now + Duration::from_millis(80)));
        let woke = woken.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(woke.duration_since(now).unwrap() >= Duration::from_millis(79));
        assert!(woken.recv_timeout(Duration::from_millis(100)).is_err());
        // A time that has passed, as after the computer slept, or that makes no sense: at once.
        wake.at(ms(now - Duration::from_secs(60)));
        woken.recv_timeout(Duration::from_secs(5)).unwrap();
        wake.at(f64::NAN);
        woken.recv_timeout(Duration::from_secs(5)).unwrap();
    }
}
