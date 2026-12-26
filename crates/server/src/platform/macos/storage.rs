//! Drives: what is mounted (`/proc/mounts` on Linux), the volume's UUID (`/dev/disk/by-uuid`) and eject (`udisksctl`).

use crate::storage::Mount;
use std::ffi::{CStr, CString, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

/// The volumes a person sees: the system's own at `/`, and what is mounted under `/Volumes` from this computer. Not the system's hidden volumes
/// (`/System/Volumes/...`, marked not to be browsed), not network shares, and not a downloaded disk image (read-only and quarantined: an
/// installer, not a drive).
pub fn listed(point: &Path, flags: u32) -> bool {
    if point == Path::new("/") {
        return true;
    }
    let has = |f: libc::c_int| flags & f as u32 != 0;
    point.starts_with("/Volumes") && has(libc::MNT_LOCAL) && !has(libc::MNT_DONTBROWSE) && !(has(libc::MNT_RDONLY) && has(libc::MNT_QUARANTINE))
}

fn text(chars: &[libc::c_char]) -> &[u8] {
    // SAFETY: the kernel terminates these fixed-size names.
    unsafe { CStr::from_ptr(chars.as_ptr()) }.to_bytes()
}

pub fn read_mounts() -> Vec<Mount> {
    // getfsstat into a buffer of our own: getmntinfo returns one shared buffer, which two threads would overwrite
    // SAFETY: a null buffer asks for the count; then the buffer and its size in bytes agree.
    let list = unsafe {
        let n = libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT);
        if n <= 0 {
            return Vec::new();
        }
        let mut v: Vec<libc::statfs> = Vec::with_capacity(n as usize + 8);
        let bytes = (v.capacity() * std::mem::size_of::<libc::statfs>()) as libc::c_int;
        let got = libc::getfsstat(v.as_mut_ptr(), bytes, libc::MNT_NOWAIT);
        v.set_len(got.max(0) as usize);
        v
    };
    list.iter()
        .filter_map(|s| {
            let point = PathBuf::from(OsStr::from_bytes(text(&s.f_mntonname)));
            listed(&point, s.f_flags).then(|| Mount {
                device: String::from_utf8_lossy(text(&s.f_mntfromname)).into_owned(),
                point,
                fstype: String::from_utf8_lossy(text(&s.f_fstypename)).into_owned(),
                // the system volume is sealed read-only on every Mac: that is not a fault
                read_only: s.f_flags & libc::MNT_RDONLY as u32 != 0 && text(&s.f_mntonname) != b"/",
            })
        })
        .collect()
}

/// The volume's UUID (the one `diskutil info` shows), from the mount point.
pub fn volume_uuid(point: &Path) -> Option<String> {
    #[repr(C, packed)]
    struct Answer {
        length: u32,
        uuid: [u8; 16],
    }
    let c = CString::new(point.as_os_str().as_bytes()).ok()?;
    // SAFETY: the request and the answer are the documented ones for a volume attribute, and the sizes agree.
    let (r, a) = unsafe {
        let mut list: libc::attrlist = std::mem::zeroed();
        list.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
        list.volattr = libc::ATTR_VOL_INFO | libc::ATTR_VOL_UUID;
        let mut a: Answer = std::mem::zeroed();
        let r = libc::getattrlist(c.as_ptr(), (&mut list as *mut libc::attrlist).cast(), (&mut a as *mut Answer).cast(), std::mem::size_of::<Answer>(), 0);
        (r, a)
    };
    let uuid = a.uuid;
    (r == 0 && uuid != [0; 16]).then(|| uuid.iter().enumerate().map(|(i, b)| format!("{}{b:02x}", if matches!(i, 4 | 6 | 8 | 10) { "-" } else { "" })).collect())
}

/// [`volume_uuid`] of the volume on `device`, if it is mounted.
pub fn uuid_of(device: &str) -> Option<String> { volume_uuid(&read_mounts().into_iter().find(|m| m.device == device)?.point) }

/// `diskutil eject`: unmounts every volume of the disk and lets it be unplugged. No administrator rights are needed for a drive the person
/// plugged in.
pub fn eject(point: &Path) -> Result<String, String> {
    let o = std::process::Command::new("/usr/sbin/diskutil").arg("eject").arg(point).output().map_err(|e| format!("diskutil: {e}"))?;
    if o.status.success() {
        log::info!("storage: ejected {}", point.display());
        return Ok(crate::msg::keyed("storage.eject_done", &[]));
    }
    let who = open_by(point);
    let said = format!("{}{}", String::from_utf8_lossy(&o.stderr), String::from_utf8_lossy(&o.stdout)).trim().to_string();
    log::warn!("storage: diskutil eject {}: {said}", point.display());
    Err(if who.is_empty() {
        crate::msg::keyed("storage.eject_refused_macos", &[])
    } else {
        crate::msg::keyed("storage.eject_open_by_macos", &[("who", who.join(", ").into())])
    })
}

/// The names of the programs, other than this one, that `lsof -Fpc` lists.
pub fn parse_lsof(out: &str, me: u32) -> Vec<String> {
    let mut names = std::collections::BTreeSet::new();
    let mut pid = 0u32;
    for line in out.lines() {
        match line.split_at_checked(1) {
            Some(("p", p)) => pid = p.parse().unwrap_or(0),
            Some(("c", c)) if pid != me => {
                names.insert(c.to_string());
            }
            _ => {}
        }
    }
    names.into_iter().collect()
}

fn open_by(point: &Path) -> Vec<String> {
    // `lsof +f -- <mount point>` lists what has a file open anywhere on that volume
    let o = std::process::Command::new("/usr/sbin/lsof").args(["-Fpc", "+f", "--"]).arg(point).output();
    o.map(|o| parse_lsof(&String::from_utf8_lossy(&o.stdout), std::process::id())).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_volumes_a_person_sees_are_listed() {
        let f = |v: &[libc::c_int]| v.iter().fold(0u32, |a, b| a | *b as u32);
        let local = f(&[libc::MNT_LOCAL]);
        assert!(listed(Path::new("/"), 0));
        assert!(listed(Path::new("/Volumes/ASTRO"), local));
        assert!(!listed(Path::new("/Volumes/Recovery"), local | f(&[libc::MNT_DONTBROWSE])));
        assert!(!listed(Path::new("/System/Volumes/Data"), local));
        assert!(!listed(Path::new("/dev"), local));
        assert!(!listed(Path::new("/Volumes/Share"), 0), "a network share");
        assert!(!listed(Path::new("/Volumes/SkyCtl"), local | f(&[libc::MNT_RDONLY, libc::MNT_QUARANTINE])), "a downloaded disk image");
        assert!(listed(Path::new("/Volumes/ASTRO"), local | f(&[libc::MNT_RDONLY])), "a drive that came back read-only is said, not hidden");
    }

    /// With real volumes, made as disk images: FAT32 and exFAT, as the drives people bring. They appear under `/Volumes` while the test runs, so
    /// it is for a CI runner (`--ignored`).
    #[test]
    #[ignore = "attaches disk images: run on a CI runner"]
    fn a_fat_and_an_exfat_volume_are_listed_followed_and_ejected() {
        let d = std::env::temp_dir().join(format!("skyctl-mac-images-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let hdiutil = |args: &[&str]| {
            let o = std::process::Command::new("/usr/bin/hdiutil").args(args).output().unwrap();
            assert!(o.status.success(), "hdiutil {args:?}: {}", String::from_utf8_lossy(&o.stderr));
        };
        for (fs, fstype, name) in [("MS-DOS FAT32", "msdos", "SKYFAT"), ("ExFAT", "exfat", "SKYEXFAT")] {
            let image = d.join(format!("{name}.dmg"));
            let image = image.to_str().unwrap();
            hdiutil(&["create", "-size", "80m", "-fs", fs, "-volname", name, image]);
            hdiutil(&["attach", image]);
            let point = PathBuf::from("/Volumes").join(name);
            let m = read_mounts().into_iter().find(|m| m.point == point).expect("the volume is listed");
            assert_eq!((m.fstype.as_str(), m.read_only), (fstype, false), "{m:?}");
            assert_eq!(crate::storage::max_file_bytes(&m.fstype).is_some(), fstype == "msdos");
            assert!(uuid_of(&m.device).is_some(), "a UUID to follow the drive by: {m:?}");
            std::fs::write(point.join("x"), b"x").unwrap();
            assert!(eject(&point).is_ok(), "ejected");
            assert!(!read_mounts().iter().any(|m| m.point == point));
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_programs_that_hold_a_drive_are_named_once_without_us() {
        assert_eq!(parse_lsof("p10\ncPreview\nfcwd\np11\ncskyctl-server\np12\ncPreview\np13\ncbash\n", 11), vec!["Preview".to_string(), "bash".to_string()]);
        assert!(parse_lsof("", 1).is_empty());
    }
}
