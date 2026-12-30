use std::ptr::null_mut;

use windows_sys::Win32::{
    Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
    },
    System::{
        Diagnostics::Debug::{SetThreadErrorMode, SEM_FAILCRITICALERRORS},
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOVABLE},
    },
};

use super::{Capacity, Disk, Space};

pub(super) fn capture() -> Capacity {
    // SAFETY: the counters are plain integers, and the API checks dwLength.
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    let memory = (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then_some(Space {
        total: status.ullTotalPhys,
        available: status.ullAvailPhys,
    });

    // A card reader without a card must not bring up a Windows "no disk" dialog.
    // Restore this worker thread's error mode before it rejoins the pool.
    let mut old = 0;
    let changed = unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, &mut old) } != 0;
    let mask = unsafe { GetLogicalDrives() };
    let disks = (0..26)
        .filter(|i| mask & (1 << i) != 0)
        .filter_map(|i| drive(b'A' + i))
        .collect();
    if changed {
        unsafe { SetThreadErrorMode(old, null_mut()) };
    }
    // Windows' page file counters include physical RAM. They are not swap totals.
    Capacity {
        memory,
        disks,
        swap: None,
        cpu: None,
    }
}

fn drive(letter: u8) -> Option<Disk> {
    let root = [letter as u16, b':' as u16, b'\\' as u16, 0];
    // SAFETY: root is NUL-terminated, all output buffers are sized for the
    // declared capacity and the optional volume label/serial are never requested.
    let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
    if !matches!(kind, DRIVE_FIXED | DRIVE_REMOVABLE) {
        return None;
    }
    let (mut available, mut total) = (0, 0);
    let ok = unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut available, &mut total, null_mut()) };
    if ok == 0 || total == 0 || available > total {
        return None;
    }
    let mut fs = [0u16; 32];
    let ok = unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            null_mut(),
            0,
            null_mut(),
            null_mut(),
            null_mut(),
            fs.as_mut_ptr(),
            fs.len() as u32,
        )
    };
    let end = fs.iter().position(|n| *n == 0).unwrap_or(fs.len());
    let format = String::from_utf16_lossy(&fs[..end]);
    Some(Disk {
        name: format!("{}:", letter as char),
        format: if ok != 0 && super::valid_format(&format) {
            format
        } else {
            "Disk".into()
        },
        removable: kind == DRIVE_REMOVABLE,
        // Total and available are for this user. Volume-wide free space can
        // be unrelated to that total on a machine with per-user quotas.
        free: None,
        space: Space { total, available },
    })
}
