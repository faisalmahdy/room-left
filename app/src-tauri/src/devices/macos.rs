use std::collections::HashSet;
use std::ffi::CStr;
use std::ptr::null_mut;
use std::sync::OnceLock;

use super::{Capacity, Disk, Space};

fn memory() -> Option<Space> {
    // Keep a single send right for the process instead of acquiring one on
    // every sample. The first three counters exist on every supported macOS.
    static HOST: OnceLock<libc::host_t> = OnceLock::new();
    #[allow(deprecated)]
    let host = *HOST.get_or_init(|| unsafe { libc::mach_host_self() });
    let mut count = libc::HOST_VM_INFO64_COUNT;
    let mut total = 0_u64;
    let mut size = size_of::<u64>();
    let mut mib = [libc::CTL_HW, libc::HW_MEMSIZE];
    // SAFETY: sysctl and host_statistics64 get writable, correctly sized outputs,
    // respectively in bytes and machine integers. No values are written to sysctl.
    unsafe {
        let mut vm: libc::vm_statistics64 = std::mem::zeroed();
        let page = libc::sysconf(libc::_SC_PAGESIZE);
        if page <= 0
            || libc::sysctl(
                mib.as_mut_ptr(),
                2,
                (&raw mut total).cast(),
                &mut size,
                null_mut(),
                0,
            ) != 0
            || size != size_of::<u64>()
            || total == 0
            || libc::host_statistics64(host, libc::HOST_VM_INFO64, (&raw mut vm).cast(), &mut count)
                != 0
            || count < 3
        {
            return None;
        }
        // Estimate reclaimable memory; free_count already includes speculative pages.
        let available = (u64::from(vm.free_count) + u64::from(vm.inactive_count)) * page as u64;
        Some(Space {
            total,
            available: available.min(total),
        })
    }
}

fn swap() -> Option<Space> {
    let mut mib = [libc::CTL_VM, libc::VM_SWAPUSAGE];
    let mut size = size_of::<libc::xsw_usage>();
    // SAFETY: VM_SWAPUSAGE writes an xsw_usage, with its length in bytes.
    unsafe {
        let mut out: libc::xsw_usage = std::mem::zeroed();
        let ok = libc::sysctl(
            mib.as_mut_ptr(),
            2,
            (&raw mut out).cast(),
            &mut size,
            null_mut(),
            0,
        );
        (ok == 0 && size == size_of::<libc::xsw_usage>() && out.xsu_total > 0).then_some(Space {
            total: out.xsu_total,
            available: out.xsu_avail,
        })
    }
}

fn text(bytes: &[libc::c_char]) -> &str {
    // SAFETY: c_char has the size and alignment of u8. Bound the search to the
    // actual buffer, including when a path is truncated or not valid UTF-8.
    let bytes = unsafe { std::slice::from_raw_parts(bytes.as_ptr().cast::<u8>(), bytes.len()) };
    CStr::from_bytes_until_nul(bytes)
        .ok()
        .and_then(|s| s.to_str().ok())
        .unwrap_or("")
}

fn disks() -> Vec<Disk> {
    // Only look at the startup volume and local drives under /Volumes. Avoid
    // network mounts, APFS helper volumes and the system/data double count.
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    // SAFETY: getfsstat writes at most the buffer length in bytes. NOWAIT
    // enumerates cached mounts without asking unavailable servers to respond.
    let mut mounts = vec![unsafe { std::mem::zeroed::<libc::statfs>() }; 256];
    let len = std::mem::size_of_val(mounts.as_slice()) as i32;
    let count = unsafe { libc::getfsstat(mounts.as_mut_ptr(), len, libc::MNT_NOWAIT) };
    mounts.truncate(count.max(0) as usize);
    mounts.sort_by_key(|m| text(&m.f_mntonname) != "/");
    for mount in mounts {
        let path = text(&mount.f_mntonname);
        let device = text(&mount.f_mntfromname);
        if mount.f_flags & libc::MNT_LOCAL as u32 == 0
            || !device.starts_with("/dev/disk")
            || !(path == "/" || path.starts_with("/Volumes/"))
        {
            continue;
        }
        let format = text(&mount.f_fstypename);
        let key = if format == "apfs" {
            device
                .trim_start_matches("/dev/disk")
                .split('s')
                .next()
                .unwrap_or(device)
        } else {
            device
        };
        // SAFETY: text() already checked the path terminator. Read fresh counters
        // for each selected filesystem instead of the NOWAIT cache above.
        let mut stat: libc::statfs = unsafe { std::mem::zeroed() };
        if seen.contains(key) || unsafe { libc::statfs(mount.f_mntonname.as_ptr(), &mut stat) } != 0
        {
            continue;
        }
        let unit = u64::from(stat.f_bsize);
        let total = stat.f_blocks.saturating_mul(unit);
        if total == 0 || total > super::MAX_BYTES {
            continue;
        }
        seen.insert(key.to_owned());
        let available = stat.f_bavail.saturating_mul(unit).min(total);
        let free = stat.f_bfree.saturating_mul(unit).clamp(available, total);
        result.push(Disk {
            name: if path == "/" {
                "/".into()
            } else {
                format!("Volume {}", result.len() + 1)
            },
            format: if super::valid_format(format) {
                format.to_ascii_uppercase()
            } else {
                "Disk".into()
            },
            // A mount path alone cannot distinguish a removable device from a fixed drive.
            removable: false,
            space: Space { total, available },
            free: Some(free),
        });
        if result.len() == 32 {
            break;
        }
    }
    result
}

pub(super) fn capture() -> Capacity {
    Capacity {
        memory: memory(),
        swap: swap(),
        cpu: None,
        disks: disks(),
    }
}
