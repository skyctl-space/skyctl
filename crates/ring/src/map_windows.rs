//! The shared memory on Windows: a section backed by the paging file (`CreateFileMappingW` with no file), mapped with `MapViewOfFile`.
//! It lives as long as some process holds a handle to it or a view of it, like the Linux `memfd`. It is charged against the system's commit
//! limit when it is created, and takes physical memory as its pages are written. There is no counterpart of `MADV_REMOVE`, so a finished
//! slot's memory is not given back before the ring is closed (`Ring::release_slot_memory` does nothing).

use crate::{RingHandle, RingHandleRef};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::System::Memory::{CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, VirtualQuery, FILE_MAP_ALL_ACCESS, MEMORY_BASIC_INFORMATION, MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE};

pub struct Mapping {
    ptr: *mut u8,
    len: usize,
}

// The memory is shared on purpose and all access to the shared parts goes through atomics (see lib.rs).
unsafe impl Send for Mapping {}
unsafe impl Sync for Mapping {}

impl Mapping {
    pub fn ptr(&self) -> *mut u8 { self.ptr }
    pub fn len(&self) -> usize { self.len }

    pub fn create(len: usize) -> std::io::Result<(RingHandle, Mapping)> {
        // SAFETY: no name and no security attributes; the handle is checked and owned at once.
        let h = unsafe { CreateFileMappingW(INVALID_HANDLE_VALUE, std::ptr::null(), PAGE_READWRITE, (len as u64 >> 32) as u32, len as u32, std::ptr::null()) };
        if h.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: a new handle that nothing else owns.
        let handle = unsafe { OwnedHandle::from_raw_handle(h) };
        let mut m = map(&handle)?;
        m.len = len; // the view is rounded up to whole pages
        Ok((handle, m))
    }

    pub fn from_fd(handle: RingHandleRef<'_>) -> std::io::Result<Mapping> { map(&handle) }
}

/// Maps the whole section; its size is what the system says the view holds.
fn map(handle: &impl AsRawHandle) -> std::io::Result<Mapping> {
    // SAFETY: a valid section handle (the caller owns or borrows it); 0 bytes means the whole section.
    let view = unsafe { MapViewOfFile(handle.as_raw_handle(), FILE_MAP_ALL_ACCESS, 0, 0, 0) };
    if view.Value.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `view` is mapped and `info` has the size passed.
    if unsafe { VirtualQuery(view.Value, &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
        let e = std::io::Error::last_os_error();
        unsafe { UnmapViewOfFile(view) };
        return Err(e);
    }
    Ok(Mapping { ptr: view.Value as *mut u8, len: info.RegionSize })
}

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: the view this value mapped.
        unsafe { UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.ptr as *mut _ }) };
    }
}
