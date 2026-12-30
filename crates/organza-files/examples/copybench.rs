use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;
use std::{env, fs, thread};
fn main() {
    let a: Vec<String> = env::args().collect();
    let (what, from, to) = (a[1].as_str(), PathBuf::from(&a[2]), PathBuf::from(&a[3]));
    if what == "make" {
        for i in 0..10_000 {
            let f = from.join((i % 100).to_string());
            fs::create_dir_all(&f).unwrap();
            fs::write(f.join(format!("f{i}")), vec![i as u8; 4096]).unwrap();
        }
        return;
    }
    let mut times = Vec::new();
    for _ in 0..4 {
        let _ = fs::remove_dir_all(&to);
        let s = Instant::now();
        match what {
            "copy" => organza_files::copy(&from, &to, &mut |_| true).unwrap(),
            "move" => {
                let src = from.with_extension("tmp");
                organza_files::copy(&from, &src, &mut |_| true).unwrap();
                let s = Instant::now();
                let moved = organza_files::relocate(&src, &to, &mut |_| true).unwrap();
                assert!(matches!(moved, organza_files::Moved::Whole));
                times.push(s.elapsed().as_secs_f64());
                continue;
            }
            _ => threads(what.parse().unwrap(), &from, &to),
        }
        times.push(s.elapsed().as_secs_f64());
    }
    let _ = fs::remove_dir_all(&to);
    let mut rest = times[1..].to_vec();
    rest.sort_by(f64::total_cmp);
    println!("{what} L={:?} {} -> {}: median {:.2} of {times:.2?}", env::var("L").ok(), from.display(), to.display(), rest[1]);
}
fn threads(n: usize, from: &Path, to: &Path) {
    fs::create_dir(to).unwrap();
    let dirs: Vec<_> = fs::read_dir(from).unwrap().map(|d| d.unwrap().file_name()).collect();
    let next = AtomicUsize::new(0);
    thread::scope(|s| {
        for _ in 0..n {
            s.spawn(|| {
                while let Some(d) = dirs.get(next.fetch_add(1, Relaxed)) {
                    organza_files::copy(&from.join(d), &to.join(d), &mut |_| true).unwrap();
                }
            });
        }
    });
}
