//! A program in an app bundle gives the system a notification, and finds it in the list of the system.
//!
//! It runs on GitHub alone, where nobody looks: on somebody's Mac it would put the notification in their list and the
//! program in their settings.

use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use std::{fs, process, thread};

use organza::Notification;
use organza_macos::sys::block::Block;
use organza_macos::sys::foundation::NSArray;
use organza_macos::sys::user_notifications::{UNNotification, UNUserNotificationCenter};
use organza_macos::sys::{Object, autoreleasepool};
use organza_macos::{WindowOptions, run};

const NAME: &str = "OrganzaNotes";
/// Says to this program that it is the one in the bundle.
const IN_BUNDLE: &str = "--in-a-bundle";
const LIMIT: Duration = Duration::from_secs(20);

static FOUND: AtomicUsize = AtomicUsize::new(0);

pub fn main() {
    if std::env::args().any(|word| word == IN_BUNDLE) {
        notify();
    }
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        return println!("A notification is shown on GitHub alone.");
    }
    let bundle = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{NAME}.app"));
    let _ = fs::remove_dir_all(&bundle);
    let programs = bundle.join("Contents/MacOS");
    fs::create_dir_all(&programs).expect("a place for the bundle");
    fs::copy(std::env::current_exe().expect("this program"), programs.join(NAME)).expect("a copy of this program");
    let about = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>\
         <key>CFBundleIdentifier</key><string>org.example.organza-notes</string>\
         <key>CFBundleName</key><string>{NAME}</string><key>CFBundleExecutable</key><string>{NAME}</string>\
         <key>CFBundlePackageType</key><string>APPL</string><key>LSUIElement</key><true/></dict></plist>"
    );
    fs::write(bundle.join("Contents/Info.plist"), about).expect("the words about the bundle");
    let signed = Command::new("codesign").args(["--force", "--sign", "-"]).arg(&bundle).status();
    assert!(signed.expect("codesign").success());

    let said = Path::new(env!("CARGO_TARGET_TMPDIR")).join("notification.txt");
    let _ = fs::remove_file(&said);
    let mut open = Command::new("open");
    open.args(["-n", "-W", "--stdout"]).arg(&said).arg("--stderr").arg(&said).arg(&bundle).args(["--args", IN_BUNDLE]);
    assert!(open.status().expect("open").success());
    let said = fs::read_to_string(&said).expect("what the program said");
    print!("{said}");
    assert!(said.contains("in the list: Ada / Lunch at noon?"), "the system has the notification");
}

/// Shows a notification, and ends once the system lists it.
fn notify() -> ! {
    organza_macos::quiet_notifications();
    thread::spawn(|| {
        let start = Instant::now();
        while start.elapsed() < LIMIT {
            thread::sleep(Duration::from_millis(300));
            autoreleasepool(|| UNUserNotificationCenter::current().list(&Block::new(look)));
            if FOUND.load(Ordering::SeqCst) > 0 {
                process::exit(0);
            }
        }
        eprintln!("the system does not list it");
        process::exit(1);
    });
    run(WindowOptions { activate: false, ..Default::default() }, |ui| {
        ui.notify(Notification::new("Ada").text("Lunch at noon?").tag("lunch"));
        Box::new(())
    })
}

/// Looks through the notifications that the system lists.
fn look(list: *const Object) {
    // SAFETY: the system passes an array of notifications.
    let Some(list) = (unsafe { list.cast::<NSArray>().as_ref() }) else { return };
    for shown in list.iter() {
        // SAFETY: as above.
        let shown = unsafe { &*std::ptr::from_ref::<Object>(&shown).cast::<UNNotification>() };
        let content = shown.request().content();
        println!("in the list: {} / {}", content.title(), content.body());
        FOUND.fetch_add(1, Ordering::SeqCst);
    }
}
