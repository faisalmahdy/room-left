//! Linux desktop builds use the same counters and generic names as the
//! standalone Python reporter. The Linux service itself doesn't need Tauri.
use std::collections::HashSet;
use std::ffi::CString;
use std::fs;
use std::path::Path;

use super::{Capacity, Disk, Space};

fn ram(text: &str, total: &str, available: &str) -> Option<Space> {
    let kib = |name: &str| {
        let mut fields = text
            .lines()
            .find_map(|line| line.strip_prefix(name))?
            .split_whitespace();
        let value = fields.next()?.parse::<u64>().ok()?;
        (fields.next()? == "kB").then_some(value)?.checked_mul(1024)
    };
    let space = Space {
        total: kib(total)?,
        available: kib(available)?,
    };
    space.valid().then_some(space)
}

fn removable(dev: &str) -> bool {
    let Ok(mut block) = Path::new("/sys/dev/block").join(dev).canonicalize() else {
        return false;
    };
    if block.join("partition").exists() {
        block.pop();
    }
    block.to_string_lossy().contains("/usb")
        || fs::read_to_string(block.join("removable")).is_ok_and(|s| s.trim() == "1")
}

fn disks(text: &str) -> Vec<Disk> {
    let mut mounts = Vec::new();
    for line in text.lines() {
        let Some((before, after)) = line.split_once(" - ") else {
            continue;
        };
        let mut fields = before.split_whitespace();
        let mut info = after.split_whitespace();
        let (Some(dev), Some(path), Some(format), Some(source)) =
            (fields.nth(2), fields.nth(1), info.next(), info.next())
        else {
            continue;
        };
        // Exclude network and virtual mounts. A Btrfs filesystem may have a
        // different device number for every subvolume of one underlying disk.
        if !matches!(
            format,
            "btrfs"
                | "ext2"
                | "ext3"
                | "ext4"
                | "exfat"
                | "f2fs"
                | "fuseblk"
                | "hfsplus"
                | "jfs"
                | "ntfs"
                | "ntfs3"
                | "vfat"
                | "xfs"
                | "zfs"
        ) || !(source.starts_with("/dev/") || format == "zfs")
            || matches!(
                path.split('/').nth(1),
                Some("boot" | "efi" | "dev" | "proc" | "sys")
            )
        {
            continue;
        }
        let key = if format == "btrfs" { source } else { dev };
        mounts.push((path.len(), path, key, dev, format));
    }
    mounts.sort_unstable();
    let mut seen = HashSet::new();
    let mut disks = Vec::new();
    for (_, mount, key, dev, format) in mounts {
        if seen.contains(key) {
            continue;
        }
        let decoded = mount
            .replace(r"\040", " ")
            .replace(r"\011", "\t")
            .replace(r"\012", "\n")
            .replace(r"\134", "\\");
        let Ok(path) = CString::new(decoded) else {
            continue;
        };
        // SAFETY: the path is NUL-terminated and the writable buffer has
        // the exact type required by statvfs. Only read it after success.
        let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
        if unsafe { libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) } != 0 {
            continue;
        }
        let stat = unsafe { stat.assume_init() };
        let unit = if stat.f_frsize != 0 {
            stat.f_frsize
        } else {
            stat.f_bsize
        } as u64;
        let bytes = |blocks: libc::fsblkcnt_t| (blocks as u64).saturating_mul(unit);
        let total = bytes(stat.f_blocks);
        if !(1..=super::MAX_BYTES).contains(&total) {
            continue;
        }
        let free = bytes(stat.f_bfree).min(total);
        let available = bytes(stat.f_bavail).min(free);
        let removable = removable(dev);
        let name = match mount {
            "/" | "/home" | "/data" | "/srv" | "/var" => mount.to_owned(),
            _ => format!(
                "{} {}",
                if removable { "Removable" } else { "Volume" },
                disks.len() + 1
            ),
        };
        disks.push(Disk {
            name,
            format: format.into(),
            removable,
            free: Some(free),
            space: Space { total, available },
        });
        seen.insert(key);
        if disks.len() == 32 {
            break;
        }
    }
    disks
}

pub(super) fn capture() -> Capacity {
    let text = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let mounts = fs::read("/proc/self/mountinfo").unwrap_or_default();
    Capacity {
        memory: ram(&text, "MemTotal:", "MemAvailable:"),
        swap: ram(&text, "SwapTotal:", "SwapFree:"),
        cpu: None,
        disks: disks(&String::from_utf8_lossy(&mounts)),
    }
}
