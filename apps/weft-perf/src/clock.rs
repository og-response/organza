//! Holds the CPU's clock up while `--auto` measures, as `gpui_perf` does: a
//! helper process spins on a performance core, so that CPU time per frame
//! measures the work and not the clock macOS picked for a mostly idle thread.
//!
//! Derived from `gpui_perf` (Apache-2.0) and changed. See NOTICE.

use std::process::{Child, Command};

pub const HOLD_CLOCK_FLAG: &str = "--hold-clock";

pub struct ClockHold(Option<Child>);

impl ClockHold {
    pub fn start() -> Self {
        if !cfg!(target_os = "macos") || std::env::args().any(|arg| arg == "--no-hold-clock") {
            return ClockHold(None);
        }
        let child = std::env::current_exe()
            .and_then(|exe| Command::new(exe).arg(HOLD_CLOCK_FLAG).spawn())
            .inspect_err(|error| eprintln!("could not start the clock holder: {error}"))
            .ok();
        ClockHold(child)
    }

    pub fn is_holding(&self) -> bool {
        self.0.is_some()
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for ClockHold {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The helper is only started on macOS.
#[cfg(not(unix))]
pub fn hold() -> ! {
    std::process::exit(0)
}

/// The helper: spins at the main thread's quality of service until its
/// parent exits.
#[cfg(unix)]
pub fn hold() -> ! {
    const QOS_CLASS_USER_INTERACTIVE: libc::c_uint = 0x21;
    #[cfg(target_os = "macos")]
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(qos_class: libc::c_uint, relative_priority: libc::c_int) -> libc::c_int;
    }
    // SAFETY: sets the calling thread's own quality of service.
    #[cfg(target_os = "macos")]
    unsafe {
        pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0)
    };
    let _ = QOS_CLASS_USER_INTERACTIVE;
    // SAFETY: getppid only reads the parent's id.
    let parent = unsafe { libc::getppid() };
    let mut value = 0u64;
    loop {
        for _ in 0..1_000_000 {
            value = std::hint::black_box(value.wrapping_mul(6364136223846793005).wrapping_add(1));
        }
        // SAFETY: as above.
        if unsafe { libc::getppid() } != parent {
            std::process::exit(0);
        }
    }
}
