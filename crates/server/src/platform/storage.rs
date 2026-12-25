//! The drives, as `/proc/mounts` lists them on Linux, and their ejecting (Windows mounts them itself). The system drive is left out, as the root filesystem is on Linux: a folder there is the computer's own disk.
//!
//! A drive's `device` is its volume's id written as a path, `//?/Volume{...}/`, so that "the same drive under another letter" is found by the
//! code that finds a Linux drive by its UUID.

use crate::storage::Mount;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{CM_Get_Parent, CM_Request_Device_EjectW, PNP_VetoOutstandingOpen, PNP_VetoPendingClose, PNP_VetoTypeUnknown, PNP_VetoWindowsApp, PNP_VetoWindowsService, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW, CR_SUCCESS, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, HDEVINFO, PNP_VETO_TYPE, SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W, SP_DEVINFO_DATA};
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FlushFileBuffers, GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW, GetVolumeNameForVolumeMountPointW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows_sys::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_FAILCRITICALERRORS};
use windows_sys::Win32::System::Ioctl::{FSCTL_DISMOUNT_VOLUME, FSCTL_LOCK_VOLUME, GUID_DEVINTERFACE_DISK, IOCTL_STORAGE_EJECT_MEDIA, IOCTL_STORAGE_GET_DEVICE_NUMBER, STORAGE_DEVICE_NUMBER, PropertyStandardQuery, StorageDeviceProperty, IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_QUERY};
use windows_sys::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOVABLE};
use windows_sys::Win32::System::IO::DeviceIoControl;

const READ_ONLY_VOLUME: u32 = 0x0008_0000; // FILE_READ_ONLY_VOLUME
const BUS_USB: i32 = 7; // BusTypeUsb

fn system_drive() -> String { std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()).to_uppercase() }

fn root(letter: char) -> Vec<u16> { super::wide(format!("{letter}:\\")) }

/// The drive letter a path starts with.
fn letter(path: &Path) -> Option<char> {
    use std::path::{Component, Prefix};
    match path.components().next()? {
        Component::Prefix(p) => match p.kind() {
            Prefix::Disk(d) | Prefix::VerbatimDisk(d) => Some((d as char).to_ascii_uppercase()),
            _ => None,
        },
        _ => None,
    }
}

/// `FAT32` is `vfat` to the code that splits files before 4 GB.
fn fstype(name: &str) -> String {
    match name {
        "FAT32" | "FAT" => "vfat".into(),
        other => other.to_lowercase(),
    }
}

pub fn read_mounts() -> Vec<Mount> {
    // an empty card reader must answer "no drive", not put a dialog on the screen
    // SAFETY: a documented flag.
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS) };
    let letters = unsafe { GetLogicalDrives() };
    let system = system_drive();
    ('A'..='Z').enumerate().filter(|(i, l)| letters & (1 << i) != 0 && !system.starts_with(*l)).filter_map(|(_, l)| {
        let r = root(l);
        // SAFETY: terminated strings and buffers of the lengths given.
        let kind = unsafe { GetDriveTypeW(r.as_ptr()) };
        if kind != DRIVE_FIXED && kind != DRIVE_REMOVABLE {
            return None; // a network share, a CD or a RAM disk is not listed
        }
        let (mut fs, mut flags) = ([0u16; 32], 0u32);
        if unsafe { GetVolumeInformationW(r.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut(), std::ptr::null_mut(), &mut flags, fs.as_mut_ptr(), fs.len() as u32) } == 0 {
            return None; // nothing in it, or not formatted
        }
        let mut id = [0u16; 64];
        let device = if unsafe { GetVolumeNameForVolumeMountPointW(r.as_ptr(), id.as_mut_ptr(), id.len() as u32) } != 0 {
            String::from_utf16_lossy(&id[..id.iter().position(|&c| c == 0).unwrap_or(0)]).replace('\\', "/")
        } else {
            String::new()
        };
        let name = String::from_utf16_lossy(&fs[..fs.iter().position(|&c| c == 0).unwrap_or(0)]);
        Some(Mount { device, point: PathBuf::from(format!("{l}:\\")), fstype: fstype(&name), read_only: flags & READ_ONLY_VOLUME != 0 })
    }).collect()
}

/// Ejects the drive `point` is on, as "Safely Remove Hardware" does, with no administrator rights: a drive on USB (a stick, a disk, a card
/// reader) is asked to leave through Plug and Play, which refuses while a file is open on it; a card in a reader that is not on USB has its
/// media ejected, after the volume was locked (which fails while a file is open). Never the system disk, never one of the computer's own.
pub fn eject(point: &Path) -> Result<String, String> {
    let fixed = || crate::msg::keyed("storage.eject_fixed", &[]);
    let l = letter(point).ok_or_else(fixed)?;
    if system_drive().starts_with(l) || !is_removable(point) {
        return Err(fixed());
    }
    flush(l);
    if on_usb(l) {
        let number = disk_number(l).ok_or_else(|| failed("Windows did not say which disk it is"))?;
        if system_drive().chars().next().and_then(disk_number) == Some(number) {
            return Err(fixed()); // another partition of the disk Windows runs from
        }
        let disk = disk_devinst(number).ok_or_else(|| failed("the disk was not found"))?;
        remove_device(disk)?;
    } else {
        eject_media(l)?;
    }
    log::info!("storage: ejected {l}:");
    Ok("Safe to remove the drive.".into())
}

fn failed(why: &str) -> String {
    crate::msg::keyed("storage.eject_failed", &[("why", why.to_string())])
}

/// A handle on the volume `l:` (`access` 0 is enough to ask about it and needs no rights).
struct Volume(HANDLE);

impl Volume {
    fn open(l: char, access: u32) -> Option<Volume> {
        let path = super::wide(format!(r"\\.\{l}:"));
        // SAFETY: a terminated path; the handle is closed by `Drop`.
        let h = unsafe { CreateFileW(path.as_ptr(), access, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut()) };
        (h != INVALID_HANDLE_VALUE).then_some(Volume(h))
    }

    /// An ioctl without input or output.
    fn control(&self, code: u32) -> bool {
        let mut n = 0;
        // SAFETY: no buffers.
        unsafe { DeviceIoControl(self.0, code, std::ptr::null(), 0, std::ptr::null_mut(), 0, &mut n, std::ptr::null_mut()) != 0 }
    }
}

impl Drop for Volume {
    fn drop(&mut self) {
        // SAFETY: opened above, closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// Writes out what Windows still holds for the drive. Best effort: it needs write access to the volume, which a fixed disk gives only to an
/// administrator, and the removal below writes it out too.
fn flush(l: char) {
    if let Some(v) = Volume::open(l, GENERIC_READ | GENERIC_WRITE) {
        // SAFETY: an open handle.
        unsafe { FlushFileBuffers(v.0) };
    }
}

fn number_of(h: HANDLE) -> Option<u32> {
    // SAFETY: the structure and its size are passed.
    unsafe {
        let mut d: STORAGE_DEVICE_NUMBER = std::mem::zeroed();
        let mut n = 0;
        let ok = DeviceIoControl(h, IOCTL_STORAGE_GET_DEVICE_NUMBER, std::ptr::null(), 0, &mut d as *mut _ as *mut _, std::mem::size_of_val(&d) as u32, &mut n, std::ptr::null_mut());
        (ok != 0).then_some(d.DeviceNumber)
    }
}

/// The number of the physical disk the volume is on.
fn disk_number(l: char) -> Option<u32> {
    Volume::open(l, 0).and_then(|v| number_of(v.0))
}

/// The device node of the physical disk with this number.
fn disk_devinst(number: u32) -> Option<u32> {
    // SAFETY: the list is destroyed below; every structure has its size set, and the detail buffer (8-byte aligned) its length passed.
    unsafe {
        let set = SetupDiGetClassDevsW(&GUID_DEVINTERFACE_DISK, std::ptr::null(), std::ptr::null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
        if set == INVALID_HANDLE_VALUE as HDEVINFO {
            return None;
        }
        let mut found = None;
        for i in 0.. {
            let mut interface: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
            interface.cbSize = std::mem::size_of_val(&interface) as u32;
            if SetupDiEnumDeviceInterfaces(set, std::ptr::null(), &GUID_DEVINTERFACE_DISK, i, &mut interface) == 0 {
                break;
            }
            let mut buf = [0u64; 256];
            let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            let mut info: SP_DEVINFO_DATA = std::mem::zeroed();
            info.cbSize = std::mem::size_of_val(&info) as u32;
            if SetupDiGetDeviceInterfaceDetailW(set, &interface, detail, std::mem::size_of_val(&buf) as u32, std::ptr::null_mut(), &mut info) == 0 {
                continue;
            }
            let path = std::ptr::addr_of!((*detail).DevicePath) as *const u16;
            let h = CreateFileW(path, 0, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut());
            if h == INVALID_HANDLE_VALUE {
                continue;
            }
            let same = number_of(h) == Some(number);
            CloseHandle(h);
            if same {
                found = Some(info.DevInst);
                break;
            }
        }
        SetupDiDestroyDeviceInfoList(set);
        found
    }
}

/// Asks Plug and Play to remove the device the disk hangs on (the USB device), trying a few times: an indexer or antivirus lets go quickly.
fn remove_device(disk: u32) -> Result<(), String> {
    let mut parent = 0;
    // SAFETY: a device node found just now.
    if unsafe { CM_Get_Parent(&mut parent, disk, 0) } != CR_SUCCESS {
        return Err(failed("the disk's USB device was not found"));
    }
    let (mut code, mut veto) = (0, PNP_VetoTypeUnknown);
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(700));
        }
        let mut name = [0u16; 260];
        veto = PNP_VetoTypeUnknown;
        // SAFETY: a name buffer of the length given; with one, Windows puts nothing on the screen.
        code = unsafe { CM_Request_Device_EjectW(parent, &mut veto, name.as_mut_ptr(), name.len() as u32, 0) };
        if code == CR_SUCCESS && veto == PNP_VetoTypeUnknown {
            return Ok(());
        }
    }
    Err(refusal(veto, code))
}

/// The words for Windows' refusal: an open file (or a program that holds the drive), else the reason's number.
fn refusal(veto: PNP_VETO_TYPE, code: u32) -> String {
    if [PNP_VetoOutstandingOpen, PNP_VetoPendingClose, PNP_VetoWindowsApp, PNP_VetoWindowsService].contains(&veto) {
        return crate::msg::keyed("storage.eject_open", &[]);
    }
    crate::msg::keyed("storage.eject_refused", &[("code", format!("{code}/{veto}"))])
}

/// A card that is not on USB (a built-in reader): lock, dismount, eject.
fn eject_media(l: char) -> Result<(), String> {
    let v = Volume::open(l, GENERIC_READ | GENERIC_WRITE).ok_or_else(|| failed("Windows did not allow it"))?;
    let locked = (0..10).any(|i| {
        if i > 0 {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        v.control(FSCTL_LOCK_VOLUME)
    });
    if !locked {
        return Err(crate::msg::keyed("storage.eject_open", &[]));
    }
    if !v.control(FSCTL_DISMOUNT_VOLUME) || !v.control(IOCTL_STORAGE_EJECT_MEDIA) {
        return Err(failed("the reader did not let go of the card"));
    }
    Ok(())
}

/// The volume's id from a `device` of `read_mounts`.
pub fn uuid_of(device: &str) -> Option<String> {
    let id = device.split_once("Volume{")?.1.split_once('}')?.0;
    (!id.is_empty()).then(|| id.to_string())
}

fn on_usb(l: char) -> bool {
    let path = super::wide(format!(r"\\.\{l}:"));
    // SAFETY: opened for no access (only the query), checked and closed here; the buffers have the sizes passed.
    unsafe {
        let h = CreateFileW(path.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut());
        if h == INVALID_HANDLE_VALUE {
            return false;
        }
        let query = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceProperty, QueryType: PropertyStandardQuery, AdditionalParameters: [0] };
        let mut out = [0u64; 128];
        let mut n = 0u32;
        let ok = DeviceIoControl(h, IOCTL_STORAGE_QUERY_PROPERTY, &query as *const _ as *const _, std::mem::size_of_val(&query) as u32, out.as_mut_ptr() as *mut _, std::mem::size_of_val(&out) as u32, &mut n, std::ptr::null_mut());
        CloseHandle(h);
        ok != 0 && n as usize >= std::mem::size_of::<STORAGE_DEVICE_DESCRIPTOR>() && (*(out.as_ptr() as *const STORAGE_DEVICE_DESCRIPTOR)).BusType == BUS_USB
    }
}

/// A drive somebody plugged in: a removable one, or a disk on USB (which Windows often calls fixed).
pub fn is_removable(point: &Path) -> bool {
    let Some(l) = letter(point) else { return false };
    // SAFETY: a terminated string.
    (unsafe { GetDriveTypeW(root(l).as_ptr()) }) == DRIVE_REMOVABLE || on_usb(l)
}

/// The root of the drive a path is on, when that is not the system drive: what must be there for the folder to be used.
pub fn drive_root(path: &Path) -> Option<PathBuf> {
    let l = letter(path)?;
    (!system_drive().starts_with(l)).then(|| PathBuf::from(format!("{l}:\\")))
}

/// (total, free for this account) in bytes of the volume `path` is on.
pub fn space(path: &Path) -> Option<(u64, u64)> {
    let p = super::wide(path);
    let (mut free, mut total) = (0u64, 0u64);
    // SAFETY: a terminated path and two numbers to write.
    (unsafe { GetDiskFreeSpaceExW(p.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) } != 0).then_some((total, free))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing here ejects anything: the system drive is refused before any device is asked, and the rest only looks.
    #[test]
    fn the_system_disk_is_never_ejected_and_its_device_is_found() {
        let l = system_drive().chars().next().unwrap();
        assert!(eject(Path::new(&format!("{l}:\\"))).unwrap_err().contains("own disks"));
        assert!(eject(Path::new("relative")).is_err());
        let number = disk_number(l).expect("the system drive has a disk number");
        assert!(disk_devinst(number).is_some(), "disk {number} was not found");
    }

    #[test]
    fn an_open_file_is_said_as_such() {
        assert!(refusal(PNP_VetoOutstandingOpen, 23).contains("still open"));
        assert!(refusal(PNP_VetoTypeUnknown, 23).contains("23/0"));
    }
}
