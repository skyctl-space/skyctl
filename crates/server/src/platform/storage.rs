//! The drives, as `/proc/mounts` lists them on Linux. Read only: Windows mounts the drives itself and the person removes them with
//! "Safely Remove Hardware". The system drive is left out, as the root filesystem is on Linux: a folder there is the computer's own disk.
//!
//! A drive's `device` is its volume's id written as a path, `//?/Volume{...}/`, so that "the same drive under another letter" is found by the
//! code that finds a Linux drive by its UUID.

use crate::storage::Mount;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW, GetVolumeNameForVolumeMountPointW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows_sys::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_FAILCRITICALERRORS};
use windows_sys::Win32::System::Ioctl::{PropertyStandardQuery, StorageDeviceProperty, IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_QUERY};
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
