//! How many files at a time suit the disks of a copy.

use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::folders::unwritten;

/// A small file is mostly waiting for the disk, one place after the other. Side by side the files wait together.
const LANES: usize = 8;

/// How many small files are copied at a time: several where no disk has a head to move, as that would go back and forth.
pub(crate) fn lanes(from: &Path, to: &Path) -> usize {
    if let Ok(lanes) = std::env::var("L") { return lanes.parse().unwrap(); }
    let table = fs::read("/proc/self/mountinfo").unwrap_or_default();
    let is_quick = |path: Option<&Path>| path.is_some_and(|path| is_quick_anywhere(&table, path));
    if is_quick(Some(from)) && is_quick(to.parent()) { LANES } else { 1 }
}

/// Whether the disk of `path` reads one place as soon as another. A disk on the network waits for its answers, and one
/// that does not say is taken for one with a head.
fn is_quick_anywhere(table: &[u8], path: &Path) -> bool {
    let mount = path.canonicalize().ok().and_then(|path| mount_of(table, &path));
    mount.is_some_and(|mount| match mount.system {
        b"tmpfs" | b"nfs" | b"nfs4" | b"cifs" | b"smb3" => true,
        _ => fs::metadata(OsStr::from_bytes(&mount.source))
            .is_ok_and(|disk| has_head(&device(disk.rdev())) == Some(false)),
    })
}

struct Mount<'a> {
    system: &'a [u8],
    /// The disk, such as `/dev/sda1`, or what else its files come from.
    source: Vec<u8>,
}

/// The mount that `path` is in, from the table of the kernel: `36 35 98:0 /in /at rw master:1 - ext4 /dev/sda1 rw`.
/// The numbers of the disk do not do, as Btrfs gives its files others than those in the table.
fn mount_of<'a>(table: &'a [u8], path: &Path) -> Option<Mount<'a>> {
    let mounts = table.split(|&byte| byte == b'\n').filter_map(|line| {
        let mut words = line.split(|&byte| byte == b' ');
        let at = unwritten(words.nth(4)?);
        let mut words = words.skip_while(|word| *word != b"-").skip(1);
        let mount = Mount { system: words.next()?, source: unwritten(words.next()?) };
        path.starts_with(OsStr::from_bytes(&at)).then_some((at.len(), mount))
    });
    // The last one lies on those before it.
    mounts.max_by_key(|(length, _)| *length).map(|(_, mount)| mount)
}

/// Where the kernel tells of the disk with this number.
fn device(number: u64) -> PathBuf {
    let major = number >> 8 & 0xfff | number >> 32 & 0xffff_f000;
    let minor = number & 0xff | number >> 12 & 0xffff_ff00;
    format!("/sys/dev/block/{major}:{minor}").into()
}

/// Whether the disk turns. A part of a disk leaves that to the whole one, which it is in.
fn has_head(device: &Path) -> Option<bool> {
    let device = device.canonicalize().ok()?;
    let says = |device: &Path| fs::read_to_string(device.join("queue/rotational")).ok();
    let says = says(&device).or_else(|| says(device.parent()?))?;
    Some(says.trim() != "0")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list::tests::Scratch;

    #[test]
    fn a_path_is_in_the_mount_that_is_nearest_to_it() {
        let table = br"22 1 8:2 / / rw shared:1 - ext4 /dev/sda2 rw
30 22 0:26 /@home /home rw master:2 shared:3 - btrfs /dev/nvme0n1p3 rw
31 22 8:17 / /run/media/me/My\040Stick rw - vfat /dev/sdb1 rw
32 22 0:40 / /srv rw - nfs4 box:/files rw
33 32 0:41 / /srv rw - tmpfs tmpfs rw
broken line
";
        let mount = |path: &str| mount_of(table, Path::new(path)).map(|mount| (mount.system, mount.source));
        let right = |system: &'static str, source: &str| Some((system.as_bytes(), source.as_bytes().to_vec()));
        assert_eq!(mount("/homes/a"), right("ext4", "/dev/sda2"));
        assert_eq!(mount("/home/me/a"), right("btrfs", "/dev/nvme0n1p3"));
        assert_eq!(mount("/run/media/me/My Stick"), right("vfat", "/dev/sdb1"));
        assert_eq!(mount("/srv/a"), right("tmpfs", "tmpfs"), "it lies on the other one");
        assert!(mount_of(b"", Path::new("/")).is_none());
    }

    #[test]
    fn a_part_of_a_disk_turns_when_the_disk_does() {
        let dir = Scratch::new();
        for (disk, says) in [("ssd", "0\n"), ("hdd", "1\n")] {
            fs::create_dir_all(dir.0.join(disk).join("part")).unwrap();
            fs::create_dir(dir.0.join(disk).join("queue")).unwrap();
            fs::write(dir.0.join(disk).join("queue/rotational"), says).unwrap();
            let turns = Some(disk == "hdd");
            assert_eq!([disk.into(), format!("{disk}/part")].map(|at| has_head(&dir.0.join(at))), [turns; 2]);
        }
        assert_eq!((has_head(&dir.0), has_head(&dir.0.join("gone"))), (None, None));
    }

    #[test]
    fn the_number_of_a_disk_is_written_in_two_parts() {
        assert_eq!(device(259 << 8 | 5), Path::new("/sys/dev/block/259:5"));
        assert_eq!(device(1 << 44 | 8 << 8 | 1 << 20 | 2), Path::new("/sys/dev/block/4104:258"));
    }

    #[test]
    fn files_go_side_by_side_only_where_both_disks_are_quick() {
        let table = b"1 0 0:1 / / rw - tmpfs tmpfs rw\n";
        assert!(is_quick_anywhere(table, Path::new("/")));
        assert!(!is_quick_anywhere(table, Path::new("/no such folder")));
        assert!(!is_quick_anywhere(b"1 0 0:1 / / rw - fuse.x x rw\n", Path::new("/")));
        assert_eq!(lanes(Path::new("/no such folder"), Path::new("/a")), 1);
        assert_eq!(lanes(Path::new("/proc"), Path::new("/proc/a")), 1);
    }
}
