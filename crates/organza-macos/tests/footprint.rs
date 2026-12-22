//! What saving pages and decoding images costs in memory. The footprint is that
//! of the whole process, so this test has a process to itself: among the unit
//! tests, the textures that other tests make and drop at the same moment move it
//! by tens of megabytes either way. Keep it the only test of this file.
#![cfg(target_os = "macos")]

use organza::Image;
use organza_macos::{Headless, WindowOptions, decode_image, encode_png};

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

/// Runs `work` 5 times, and then 50 times that must not make the footprint
/// grow. The graphics driver takes more than 100 MB and gives them back when it
/// likes, so a growth counts only when it comes three times in a row.
fn again_and_again(what: &str, mut work: impl FnMut()) {
    (0..5).for_each(|_| work());
    let mut grown = 0;
    let steady = (0..3).any(|_| {
        let before = footprint();
        (0..50).for_each(|_| work());
        grown = footprint().saturating_sub(before);
        grown <= 20 << 20
    });
    assert!(steady, "50 times {what} grew the footprint by {} MB, three times in a row", grown >> 20);
}

/// An image that packs badly: 4 MB of PNG for 4.8 MB of pixels.
fn noise() -> Image {
    let (width, height) = (1200, 1000);
    let mut seed = 1u32;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let [r, g, b, _] = seed.to_le_bytes();
        [r, g, b, 255]
    };
    Image::new(width, height, (0..width * height).flat_map(|_| next()).collect::<Vec<u8>>()).unwrap()
}

#[test]
fn what_is_done_again_and_again_keeps_no_memory() {
    let options = WindowOptions { width: 800., height: 600., ..Default::default() };
    let mut headless = Headless::new(&options, 2., |_| Box::new(())).expect("a headless app");
    let path = std::env::temp_dir().join(format!("organza-footprint-{}.png", std::process::id()));
    again_and_again("saving a page", || headless.save(&path).expect("a PNG"));
    let _ = std::fs::remove_file(&path);

    // On a thread of the app, which has no autorelease pool.
    let png = encode_png(&noise()).unwrap();
    let decode = move || again_and_again("decoding an image", || drop(decode_image(&png).unwrap()));
    std::thread::spawn(decode).join().unwrap();
}
