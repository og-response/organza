//! What a frame costs, measured the way `gpui_perf` measures it: main-thread
//! CPU time and retired instructions, process CPU, the share on performance
//! cores, and the memory footprint.
//!
//! Derived from `gpui_perf` (Apache-2.0) and changed. See NOTICE.

use std::time::{Duration, Instant};

/// The value at rank `p` (0 to 1) of an ascending list, or 0 for none.
pub fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted.get(((sorted.len() as f64 - 1.) * p).round() as usize).copied().unwrap_or(0.)
}

#[cfg(unix)]
fn clock_time(clock: libc::clockid_t) -> Duration {
    let mut time = std::mem::MaybeUninit::<libc::timespec>::uninit();
    // SAFETY: clock_gettime fills `time` when it returns 0.
    unsafe {
        if libc::clock_gettime(clock, time.as_mut_ptr()) != 0 {
            return Duration::ZERO;
        }
        let time = time.assume_init();
        Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
    }
}

#[cfg(unix)]
pub fn main_thread_cpu_time() -> Duration {
    clock_time(libc::CLOCK_THREAD_CPUTIME_ID)
}

#[cfg(unix)]
fn process_cpu_time() -> Duration {
    clock_time(libc::CLOCK_PROCESS_CPUTIME_ID)
}

/// The few kernel32 calls the numbers need on Windows.
#[cfg(windows)]
mod win {
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};

    #[repr(C)]
    #[derive(Default)]
    pub struct FileTime {
        low: u32,
        high: u32,
    }

    impl FileTime {
        /// A FILETIME span is in steps of 100 ns.
        pub fn duration(&self) -> Duration {
            Duration::from_nanos(((self.high as u64) << 32 | self.low as u64) * 100)
        }
    }

    /// `PROCESS_MEMORY_COUNTERS`.
    #[repr(C)]
    #[derive(Default)]
    pub struct MemoryCounters {
        pub cb: u32,
        pub page_fault_count: u32,
        pub peak_working_set_size: usize,
        pub working_set_size: usize,
        pub quota_peak_paged_pool_usage: usize,
        pub quota_paged_pool_usage: usize,
        pub quota_peak_non_paged_pool_usage: usize,
        pub quota_non_paged_pool_usage: usize,
        pub pagefile_usage: usize,
        pub peak_pagefile_usage: usize,
    }

    type Handle = *mut core::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> Handle;
        fn GetCurrentProcess() -> Handle;
        fn GetThreadTimes(
            thread: Handle,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
        fn GetProcessTimes(
            process: Handle,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
        fn K32GetProcessMemoryInfo(process: Handle, counters: *mut MemoryCounters, cb: u32) -> i32;
        fn QueryThreadCycleTime(thread: Handle, cycles: *mut u64) -> i32;
    }

    /// CPU cycles the calling thread has run, counted at the processor's
    /// constant reference rate.
    pub fn thread_cycles() -> u64 {
        let mut cycles = 0;
        // SAFETY: the pseudo handle needs no closing, and the call writes one u64.
        unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut cycles) };
        cycles
    }

    /// The processor's reference counter, which [`thread_cycles`] is kept in.
    #[cfg(target_arch = "x86_64")]
    pub fn counter() -> u64 {
        // SAFETY: every x86-64 processor has the instruction, and it changes nothing.
        unsafe { core::arch::x86_64::_rdtsc() }
    }

    /// Elsewhere the thread's own cycles, which only move at that rate while it runs.
    #[cfg(not(target_arch = "x86_64"))]
    pub fn counter() -> u64 {
        thread_cycles()
    }

    static START: OnceLock<(Instant, u64)> = OnceLock::new();

    /// Notes the counter, so that [`cycles_per_second`] has the time since then to go by.
    #[cfg(target_arch = "x86_64")]
    pub fn start_counting() {
        START.get_or_init(|| (Instant::now(), counter()));
    }

    /// Thread cycles a second: the counter's rate since [`start_counting`], over at least
    /// 50 ms. The thread spins for what is missing of them, so a program that has run for
    /// that long before it asks is not held up.
    pub fn cycles_per_second() -> f64 {
        static RATE: OnceLock<f64> = OnceLock::new();
        *RATE.get_or_init(|| {
            let (start, cycles) = *START.get_or_init(|| (Instant::now(), counter()));
            while start.elapsed() < Duration::from_millis(50) {
                std::hint::spin_loop();
            }
            (counter() - cycles) as f64 / start.elapsed().as_secs_f64()
        })
    }

    /// Kernel and user time of the calling thread, or of the process.
    pub fn cpu_time(thread: bool) -> Duration {
        let (mut creation, mut exit, mut kernel, mut user) = Default::default();
        // SAFETY: the pseudo handles need no closing, and the call fills the four times.
        let ok = unsafe {
            if thread {
                GetThreadTimes(GetCurrentThread(), &mut creation, &mut exit, &mut kernel, &mut user)
            } else {
                GetProcessTimes(GetCurrentProcess(), &mut creation, &mut exit, &mut kernel, &mut user)
            }
        };
        if ok == 0 { Duration::ZERO } else { kernel.duration() + user.duration() }
    }

    pub fn memory() -> Option<MemoryCounters> {
        let mut counters = MemoryCounters { cb: size_of::<MemoryCounters>() as u32, ..Default::default() };
        // SAFETY: `counters` is as large as `cb` says.
        let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
        (ok != 0).then_some(counters)
    }
}

/// To be called first in `main`: the clock of the thread's cycles then needs no
/// time of its own before the first frame.
#[cfg(all(windows, target_arch = "x86_64"))]
pub fn start_counting() {
    win::start_counting();
}

#[cfg(not(any(target_os = "macos", all(windows, target_arch = "x86_64"))))]
pub fn start_counting() {}

/// `GetThreadTimes` moves in steps of a scheduler tick (15.6 ms), far longer
/// than a frame, so the thread's cycles are counted and turned into time.
#[cfg(windows)]
pub fn main_thread_cpu_time() -> Duration {
    Duration::from_secs_f64(win::thread_cycles() as f64 / win::cycles_per_second())
}

#[cfg(windows)]
fn process_cpu_time() -> Duration {
    win::cpu_time(false)
}

/// Instructions the calling thread has retired, from the kernel's per-thread
/// performance counters.
#[cfg(target_os = "macos")]
pub fn main_thread_instructions() -> Option<u64> {
    unsafe extern "C" {
        fn thread_selfcounts(kind: libc::c_int, buffer: *mut u64, size: usize) -> libc::c_int;
    }
    let mut counts = [0u64; 2];
    // SAFETY: kind 1 writes two counters, instructions and cycles.
    let status = unsafe { thread_selfcounts(1, counts.as_mut_ptr(), size_of_val(&counts)) };
    (status == 0).then_some(counts[0])
}

#[cfg(not(target_os = "macos"))]
pub fn main_thread_instructions() -> Option<u64> {
    None
}

#[derive(Clone, Copy)]
struct CoreCpu {
    all: u64,
    performance: u64,
}

/// The start of `rusage_info_v6`, up to the fields read here.
#[cfg(target_os = "macos")]
#[repr(C)]
struct RusageInfo {
    uuid: [u8; 16],
    user_time: u64,
    system_time: u64,
    pkg_idle_wkups: u64,
    interrupt_wkups: u64,
    pageins: u64,
    wired_size: u64,
    resident_size: u64,
    phys_footprint: u64,
    unread: [u64; 28],
    user_ptime: u64,
    system_ptime: u64,
    rest: [u64; 18],
}

/// `ri_lifetime_max_phys_footprint` in `unread`: it is the 29th u64 after the
/// uuid (from `ri_user_time`), and `unread` starts at the 9th.
#[cfg(target_os = "macos")]
const LIFETIME_MAX_FOOTPRINT: usize = 28 - 8;

#[cfg(target_os = "macos")]
fn rusage_info() -> Option<RusageInfo> {
    const RUSAGE_INFO_V6: libc::c_int = 6;
    let mut info = std::mem::MaybeUninit::<RusageInfo>::zeroed();
    // SAFETY: `info` is as large as the `rusage_info_v6` the call fills in.
    unsafe {
        (libc::proc_pid_rusage(libc::getpid(), RUSAGE_INFO_V6, info.as_mut_ptr().cast()) == 0)
            .then(|| info.assume_init())
    }
}

#[cfg(target_os = "macos")]
fn core_cpu_time() -> Option<CoreCpu> {
    let info = rusage_info()?;
    Some(CoreCpu { all: info.user_time + info.system_time, performance: info.user_ptime + info.system_ptime })
}

#[cfg(not(target_os = "macos"))]
fn core_cpu_time() -> Option<CoreCpu> {
    None
}

/// The process's memory now: the footprint Activity Monitor shows on macOS,
/// the resident set on Linux, the working set on Windows.
#[cfg(target_os = "macos")]
pub fn memory_footprint() -> Option<u64> {
    Some(rusage_info()?.phys_footprint)
}

#[cfg(target_os = "linux")]
pub fn memory_footprint() -> Option<u64> {
    proc_status_kib("VmRSS:").map(|kib| kib * 1024)
}

#[cfg(windows)]
pub fn memory_footprint() -> Option<u64> {
    win::memory().map(|m| m.working_set_size as u64)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn memory_footprint() -> Option<u64> {
    None
}

/// The highest [`memory_footprint`] of the process so far. On macOS it is the
/// lifetime peak of the footprint, on Linux the resident set's high-water mark
/// and on Windows the peak working set.
#[cfg(target_os = "macos")]
pub fn peak_memory() -> Option<u64> {
    let info = rusage_info()?;
    Some(info.unread[LIFETIME_MAX_FOOTPRINT])
}

#[cfg(target_os = "linux")]
pub fn peak_memory() -> Option<u64> {
    proc_status_kib("VmHWM:").map(|kib| kib * 1024)
}

#[cfg(windows)]
pub fn peak_memory() -> Option<u64> {
    win::memory().map(|m| m.peak_working_set_size as u64)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn peak_memory() -> Option<u64> {
    None
}

#[cfg(target_os = "linux")]
fn proc_status_kib(key: &str) -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with(key))?;
    line[key.len()..].trim().trim_end_matches("kB").trim().parse().ok()
}

#[derive(Clone, Copy)]
pub struct Sample {
    at: Instant,
    process_cpu: Duration,
    main_cpu: Duration,
    memory: Option<u64>,
    core_cpu: Option<CoreCpu>,
    frames: u64,
}

impl Sample {
    pub fn take(frames: u64) -> Self {
        Sample {
            at: Instant::now(),
            process_cpu: process_cpu_time(),
            main_cpu: main_thread_cpu_time(),
            memory: memory_footprint(),
            core_cpu: core_cpu_time(),
            frames,
        }
    }
}

#[derive(Default, Clone, Copy)]
pub struct Cost {
    pub fps: f64,
    pub process_cpu_percent: f64,
    pub main_cpu_percent: f64,
    pub main_cpu_per_frame_ms: f64,
    pub performance_core_percent: Option<f64>,
    pub memory_mib: Option<f64>,
}

impl Cost {
    pub fn between(from: &Sample, to: &Sample) -> Self {
        let seconds = (to.at - from.at).as_secs_f64().max(1e-6);
        let frames = (to.frames - from.frames) as f64;
        Cost {
            fps: frames / seconds,
            process_cpu_percent: (to.process_cpu - from.process_cpu).as_secs_f64() * 100. / seconds,
            main_cpu_percent: (to.main_cpu - from.main_cpu).as_secs_f64() * 100. / seconds,
            main_cpu_per_frame_ms: if frames == 0. {
                0.
            } else {
                (to.main_cpu - from.main_cpu).as_secs_f64() * 1e3 / frames
            },
            performance_core_percent: from.core_cpu.zip(to.core_cpu).and_then(|(from, to)| {
                let all = to.all.checked_sub(from.all)?;
                let performance = to.performance.checked_sub(from.performance)?;
                (all > 0).then_some(performance as f64 * 100. / all as f64)
            }),
            memory_mib: to.memory.map(|bytes| bytes as f64 / (1024. * 1024.)),
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_busy_thread_spends_cycles_at_the_counted_rate() {
        let busiest = (0..20).map(|_| {
            let (start, cycles) = (Instant::now(), win::thread_cycles());
            while start.elapsed() < Duration::from_millis(5) {
                std::hint::spin_loop();
            }
            (win::thread_cycles() - cycles) as f64 / start.elapsed().as_secs_f64()
        });
        let share = busiest.fold(0., f64::max) / win::cycles_per_second();
        assert!((0.95..1.02).contains(&share), "{share} of the counted rate");
    }
}
