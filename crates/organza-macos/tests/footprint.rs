//! What saving a page costs in memory. The footprint is that of the whole
//! process, so this test has a process to itself: among the unit tests, the
//! textures that other tests make and drop at the same moment move it by tens
//! of megabytes either way. Keep it the only test of this file.
#![cfg(target_os = "macos")]

use organza_macos::{Headless, WindowOptions};

/// The process's physical memory footprint in bytes, as Activity Monitor shows it.
fn footprint() -> u64 {
    #[repr(C)]
    #[derive(Default)]
    struct TaskVmInfo {
        virtual_size: u64,
        region_count: i32,
        page_size: i32,
        resident_size: u64,
        resident_size_peak: u64,
        device: u64,
        device_peak: u64,
        internal: u64,
        internal_peak: u64,
        external: u64,
        external_peak: u64,
        reusable: u64,
        reusable_peak: u64,
        purgeable_volatile_pmap: u64,
        purgeable_volatile_resident: u64,
        purgeable_volatile_virtual: u64,
        compressed: u64,
        compressed_peak: u64,
        compressed_lifetime: u64,
        phys_footprint: u64,
        min_address: u64,
        max_address: u64,
    }
    unsafe extern "C" {
        static mach_task_self_: u32;
        fn task_info(task: u32, flavor: u32, info: *mut TaskVmInfo, count: *mut u32) -> i32;
    }
    const TASK_VM_INFO: u32 = 22;
    let mut info = TaskVmInfo::default();
    let mut count = (std::mem::size_of::<TaskVmInfo>() / std::mem::size_of::<u32>()) as u32;
    let status = unsafe { task_info(mach_task_self_, TASK_VM_INFO, &mut info, &mut count) };
    assert_eq!(status, 0, "task_info");
    info.phys_footprint
}

#[test]
fn saving_the_same_page_again_and_again_keeps_no_memory() {
    let options = WindowOptions { width: 800., height: 600., ..Default::default() };
    let mut headless = Headless::new(&options, 2., |_| Box::new(())).expect("a headless app");
    let path = std::env::temp_dir().join(format!("organza-footprint-{}.png", std::process::id()));
    for _ in 0..5 {
        headless.save(&path).expect("a PNG");
    }
    let before = footprint();
    for _ in 0..50 {
        headless.save(&path).expect("a PNG");
    }
    let grown = footprint().saturating_sub(before);
    let _ = std::fs::remove_file(&path);
    assert!(grown <= 20 << 20, "50 saves grew the footprint by {} MB", grown >> 20);
}
