//! The storage devices the file manager lists and copies between (ADR 0096, design 2026-12-28).
//!
//! A device is named by its identity (the filesystem UUID, the partition size and, where udev has it, the disk's USB serial), never by where it
//! is mounted: the mount point is only where the drive is now. Two mounted filesystems with one UUID (a cloned drive) cannot be told apart and are
//! flagged `duplicate_id`; a plan that involves one is refused.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The room an internal data partition keeps free on Nightbase boxes (owner's decision 13, 2026-12-28).
pub const NIGHTBASE_RESERVE: u64 = 2 * 1000 * 1000 * 1000;
/// The data partition of a Nightbase box.
pub const NIGHTBASE_DATA: &str = "/srv/data";

/// What makes one drive that drive: all three are checked before each file and after every pause.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Identity {
    pub uuid: Option<String>,
    /// The partition size in bytes.
    pub size: Option<u64>,
    /// The disk's USB serial (udev `ID_SERIAL_SHORT`).
    pub usb_serial: Option<String>,
}

impl Identity {
    /// The same drive: the UUID agrees, and so does every other part that both sides know.
    pub fn is_same(&self, other: &Identity) -> bool {
        self.uuid == other.uuid
            && (self.size.is_none() || other.size.is_none() || self.size == other.size)
            && (self.usb_serial.is_none() || other.usb_serial.is_none() || self.usb_serial == other.usb_serial)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Device {
    /// The UUID, or `path:<folder>:<device number>` for a device without one (a folder of the computer's own disk).
    pub id: String,
    pub label: String,
    /// `internal`, `sd_card`, `usb` or `fixed`.
    pub kind: &'static str,
    pub fstype: Option<String>,
    pub total: Option<u64>,
    pub free: Option<u64>,
    pub read_only: bool,
    pub problem: Option<String>,
    /// The capture drive now.
    pub capture: bool,
    /// The name of the SkyCtl folder the drive has (`skyctl` or `rustflare`), null when it has none yet. // rustflare-legacy
    pub folder: Option<String>,
    pub folder_used: Option<u64>,
    pub max_file_bytes: Option<u64>,
    pub link_mbps: Option<u32>,
    pub removable: bool,
    /// What uses the drive now: `recording`, `transfer`, `download`, `stacker`.
    pub in_use_by: Vec<&'static str>,
    pub identity: Identity,
    /// Two mounted drives have this id.
    pub duplicate_id: bool,
    /// What a room check must keep free on this drive (the internal reserve), 0 for a plugged-in drive.
    pub reserve_bytes: u64,
    /// The allocation unit: each file takes a whole number of these.
    pub cluster: u64,
    /// Where the filesystem is mounted now. Never serialised: it names the user, and is not the identity.
    #[serde(skip)]
    pub mount: PathBuf,
    /// The folder the drive's captures are in, or are made in: `<mount>/rustflare`, `<mount>/skyctl` or, for the internal disk, its data folder. // rustflare-legacy
    #[serde(skip)]
    pub root: PathBuf,
}

impl Device {
    /// The folder, relative to the mount, that a journal keeps.
    pub fn root_rel(&self) -> String {
        self.root.strip_prefix(&self.mount).map(|r| r.to_string_lossy().to_string()).unwrap_or_default()
    }
}

/// What the room check needs of a file: whole clusters.
pub fn rounded(size: u64, cluster: u64) -> u64 {
    let c = cluster.max(1);
    size.div_ceil(c) * c
}

#[cfg(unix)]
pub fn cluster_of(path: &Path) -> u64 {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return 4096 };
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 || s.f_frsize == 0 {
        return 4096;
    }
    s.f_frsize as u64
}
#[cfg(not(unix))]
pub fn cluster_of(_path: &Path) -> u64 {
    4096
}

#[cfg(unix)]
fn device_number(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).ok().map(|m| m.dev())
}
#[cfg(not(unix))]
fn device_number(_path: &Path) -> Option<u64> {
    None
}

/// The partition size and the USB serial of a block device (Linux: `/sys/dev/block` and udev's database).
#[cfg(target_os = "linux")]
fn disk_facts(device: &str) -> (Option<u64>, Option<String>) {
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::fs::FileTypeExt;
    let Ok(md) = std::fs::metadata(device) else { return (None, None) };
    if !md.file_type().is_block_device() {
        return (None, None);
    }
    let rdev = md.rdev();
    let (maj, min) = (libc::major(rdev), libc::minor(rdev));
    let size = std::fs::read_to_string(format!("/sys/dev/block/{maj}:{min}/size")).ok().and_then(|t| t.trim().parse::<u64>().ok()).map(|s| s * 512);
    let serial = std::fs::read_to_string(format!("/run/udev/data/b{maj}:{min}")).ok().and_then(|t| t.lines().find_map(|l| l.strip_prefix("E:ID_SERIAL_SHORT=").map(str::to_string)));
    (size, serial)
}
#[cfg(not(target_os = "linux"))]
fn disk_facts(_device: &str) -> (Option<u64>, Option<String>) {
    (None, None)
}

fn kind_of(internal: bool, sd_card: bool, fixed: bool) -> &'static str {
    if internal {
        if sd_card { "sd_card" } else { "internal" }
    } else if fixed {
        "fixed"
    } else {
        "usb"
    }
}

/// Every device that could hold or receive recordings, in the order `GET /api/storage/devices` lists them: the internal one first. The capture
/// drive is marked. `in_use_by` is left empty (the caller knows what runs).
pub fn discover(storage: &crate::storage::Storage) -> Vec<Device> {
    let mounts = crate::storage::read_mounts();
    let current = storage.dir();
    let infos = storage.candidates();
    let mut out: Vec<Device> = vec![];
    for info in infos {
        let root = PathBuf::from(&info.path);
        let probe: &Path = if root.is_dir() { &root } else { root.parent().unwrap_or(&root) };
        let mount = crate::storage::containing_mount(probe, &mounts).cloned();
        let mount_point = info.mount_point.as_ref().map(PathBuf::from).or_else(|| mount.as_ref().map(|m| m.point.clone())).unwrap_or_else(|| root.clone());
        let device_node = mount.as_ref().map(|m| m.device.clone()).unwrap_or_default();
        let uuid = if device_node.is_empty() { None } else { crate::storage::uuid_of(&device_node) };
        let (size, serial) = if device_node.is_empty() { (None, None) } else { disk_facts(&device_node) };
        let id = match &uuid {
            Some(u) => u.clone(),
            None => format!("path:{}:{}", root.display(), device_number(probe).unwrap_or(0)),
        };
        let removable = !info.internal && !info.fixed;
        let folder = root.file_name().map(|n| n.to_string_lossy().to_string()).filter(|n| (n == "skyctl" || n == "rustflare") && root.is_dir()); // rustflare-legacy
        let label = if info.internal { "Internal data".to_string() } else { info.label.clone() };
        out.push(Device {
            id,
            label,
            kind: kind_of(info.internal, info.sd_card, info.fixed),
            fstype: info.fstype.clone(),
            total: info.total,
            free: info.free,
            read_only: mount.as_ref().is_some_and(|m| m.read_only),
            problem: info.problem.clone(),
            capture: crate::storage::canon_loose(&root) == crate::storage::canon_loose(&current),
            folder: if info.internal { None } else { folder },
            folder_used: info.folder_used,
            max_file_bytes: info.max_file_bytes,
            link_mbps: info.link_mbps,
            removable,
            in_use_by: vec![],
            identity: Identity { uuid, size, usb_serial: serial },
            duplicate_id: false,
            reserve_bytes: if info.internal { if root.starts_with(NIGHTBASE_DATA) { NIGHTBASE_RESERVE } else { info.reserve_bytes } } else { 0 },
            cluster: cluster_of(probe),
            mount: if info.internal { root.clone() } else { mount_point },
            root,
        });
    }
    // the Nightbase data partition, when the box has one and it is not the folder already listed
    let nb = Path::new(NIGHTBASE_DATA);
    if nb.is_dir() && !holds_already(&out, nb) {
        let mount = crate::storage::containing_mount(nb, &mounts).cloned();
        let node = mount.as_ref().map(|m| m.device.clone()).unwrap_or_default();
        let uuid = if node.is_empty() { None } else { crate::storage::uuid_of(&node) };
        let (size, serial) = if node.is_empty() { (None, None) } else { disk_facts(&node) };
        let (total, free) = crate::storage::space(nb).unzip();
        out.insert(0, Device {
            id: uuid.clone().unwrap_or_else(|| format!("path:{}:{}", nb.display(), device_number(nb).unwrap_or(0))),
            label: "Internal data".into(),
            kind: "internal",
            fstype: mount.as_ref().map(|m| m.fstype.clone()),
            total,
            free,
            read_only: mount.as_ref().is_some_and(|m| m.read_only),
            problem: None,
            capture: crate::storage::canon_loose(nb) == crate::storage::canon_loose(&current),
            folder: None,
            folder_used: None,
            max_file_bytes: None,
            link_mbps: None,
            removable: false,
            in_use_by: vec![],
            identity: Identity { uuid, size, usb_serial: serial },
            duplicate_id: false,
            reserve_bytes: NIGHTBASE_RESERVE,
            cluster: cluster_of(nb),
            mount: nb.to_path_buf(),
            root: nb.to_path_buf(),
        });
    }
    // one filesystem listed twice (a bind mount, or the same volume reached by two paths) is one device, not a clone
    let mut seen: Vec<(String, Option<u64>)> = vec![];
    out.retain(|d| {
        let key = (d.id.clone(), device_number(&d.root));
        let dup = key.1.is_some() && seen.contains(&key);
        seen.push(key);
        !dup
    });
    mark_duplicates(&mut out);
    out
}

/// The partition at `nb` is listed already when a device's folder is `nb` or sits inside it (the capture folder of `/srv/data` is `/srv/data/...`: the
/// partition is that drive, not another one to offer), or when it is a folder that holds `nb`.
fn holds_already(list: &[Device], nb: &Path) -> bool {
    let nb = crate::storage::canon_loose(nb);
    list.iter().any(|d| {
        let r = crate::storage::canon_loose(&d.root);
        r.starts_with(&nb) || (nb.starts_with(&r) && r.parent().is_some())
    })
}

/// Two devices with the same id cannot be told apart: both are flagged, and a problem line says why.
pub fn mark_duplicates(list: &mut [Device]) {
    let ids: Vec<String> = list.iter().map(|d| d.id.clone()).collect();
    for d in list.iter_mut() {
        if ids.iter().filter(|i| **i == d.id).count() > 1 {
            d.duplicate_id = true;
            d.problem.get_or_insert_with(|| crate::msg::keyed("transfer.refuse.same_id", &[("id", d.id.clone())]));
        }
    }
}

/// A relative path from a request: plain names only.
pub fn rel_is_plain(rel: &str) -> bool {
    !rel.contains('\0') && !rel.starts_with('/') && !rel.split('/').any(|c| c == ".." || c == ".")
}

/// The one door to a path below a device's folder: plain names, links resolved, staying below the folder.
pub fn path_under(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let rel = rel.trim_matches('/');
    if rel.is_empty() {
        return Ok(root.to_path_buf());
    }
    crate::files::resolve(root, rel)
}

#[cfg(test)]
mod nb_tests {
    use super::*;

    fn at(root: &Path) -> Device {
        Device {
            id: "x".into(), label: "data".into(), kind: "internal", fstype: None, total: None, free: None, read_only: false, problem: None, capture: true, folder: None,
            folder_used: None, max_file_bytes: None, link_mbps: None, removable: false, in_use_by: vec![], identity: Identity { uuid: None, size: None, usb_serial: None },
            duplicate_id: false, reserve_bytes: 0, cluster: 4096, mount: root.to_path_buf(), root: root.to_path_buf(),
        }
    }

    #[test]
    fn the_data_partition_is_not_listed_again_when_a_folder_on_it_is_the_capture_folder() {
        let base = std::env::temp_dir().join(format!("skyctl-nb-{}", std::process::id()));
        let nb = base.join("data");
        let inside = nb.join("skyctl");
        std::fs::create_dir_all(&inside).unwrap();
        assert!(holds_already(&[at(&inside)], &nb), "a folder inside the partition is the partition");
        assert!(holds_already(&[at(&nb)], &nb));
        assert!(!holds_already(&[at(&base.join("usb"))], &nb), "another drive is another drive");
        assert!(!holds_already(&[], &nb));
        std::fs::remove_dir_all(base).ok();
    }
}
