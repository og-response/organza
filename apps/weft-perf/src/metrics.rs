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

pub fn main_thread_cpu_time() -> Duration {
    clock_time(libc::CLOCK_THREAD_CPUTIME_ID)
}

fn process_cpu_time() -> Duration {
    clock_time(libc::CLOCK_PROCESS_CPUTIME_ID)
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

/// The process's memory footprint: what Activity Monitor shows.
#[cfg(target_os = "macos")]
pub fn memory_footprint() -> Option<u64> {
    Some(rusage_info()?.phys_footprint)
}

#[cfg(not(target_os = "macos"))]
pub fn memory_footprint() -> Option<u64> {
    None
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
                (all > 0).then(|| performance as f64 * 100. / all as f64)
            }),
            memory_mib: to.memory.map(|bytes| bytes as f64 / (1024. * 1024.)),
        }
    }
}
