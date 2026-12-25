//! The USB devices present, from SetupAPI: what `/sys/bus/usb/devices` gives on Linux, and also whether Windows has a driver for each.
//! Nothing is opened.

use crate::sdkcheck::UsbDevice;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{CM_Get_DevNode_Status, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW, SetupDiGetDevicePropertyW, SetupDiGetDeviceRegistryPropertyW, CM_PROB_FAILED_INSTALL, DIGCF_ALLCLASSES, DIGCF_PRESENT, DN_HAS_PROBLEM, HDEVINFO, SPDRP_DEVICEDESC, SPDRP_HARDWAREID, SP_DEVINFO_DATA};
use windows_sys::Win32::Devices::Properties::DEVPKEY_Device_BusReportedDeviceDesc;
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;

const CM_PROB_NOT_CONFIGURED: u32 = 1;

fn text(buf: &[u16]) -> String { String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())]).trim().to_string() }

fn property(set: HDEVINFO, info: &SP_DEVINFO_DATA, which: u32) -> String {
    let mut b = [0u16; 512];
    // SAFETY: the buffer's size in bytes is passed; a list of strings is cut at its first.
    let ok = unsafe { SetupDiGetDeviceRegistryPropertyW(set, info, which, std::ptr::null_mut(), b.as_mut_ptr() as *mut u8, (b.len() * 2 - 2) as u32, std::ptr::null_mut()) };
    if ok == 0 { String::new() } else { text(&b) }
}

/// The name the device itself reports (`ASI715MC`), when Windows kept it; a device without a driver has only this.
fn reported_name(set: HDEVINFO, info: &SP_DEVINFO_DATA) -> String {
    let (mut b, mut kind) = ([0u16; 512], 0);
    // SAFETY: as above.
    let ok = unsafe { SetupDiGetDevicePropertyW(set, info, &DEVPKEY_Device_BusReportedDeviceDesc, &mut kind, b.as_mut_ptr() as *mut u8, (b.len() * 2 - 2) as u32, std::ptr::null_mut(), 0) };
    if ok == 0 { String::new() } else { text(&b) }
}

pub fn usb_devices() -> Vec<UsbDevice> {
    let usb = super::wide("USB");
    // SAFETY: the list is destroyed below; `info` has its size set before each call.
    let set = unsafe { SetupDiGetClassDevsW(std::ptr::null(), usb.as_ptr(), std::ptr::null_mut(), DIGCF_PRESENT | DIGCF_ALLCLASSES) };
    if set == INVALID_HANDLE_VALUE as HDEVINFO {
        return Vec::new();
    }
    let mut out = Vec::new();
    for i in 0.. {
        let mut info: SP_DEVINFO_DATA = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;
        if unsafe { SetupDiEnumDeviceInfo(set, i, &mut info) } == 0 {
            break;
        }
        let Some((vendor, product_id)) = crate::sdkcheck::ids_of(&property(set, &info, SPDRP_HARDWAREID)) else { continue };
        let product = Some(reported_name(set, &info)).filter(|n| !n.is_empty()).unwrap_or_else(|| property(set, &info, SPDRP_DEVICEDESC));
        let (mut status, mut problem) = (0, 0);
        // SAFETY: a device of this list.
        let known = unsafe { CM_Get_DevNode_Status(&mut status, &mut problem, info.DevInst, 0) } == 0;
        let no_driver = known && status & DN_HAS_PROBLEM != 0 && matches!(problem, CM_PROB_FAILED_INSTALL | CM_PROB_NOT_CONFIGURED);
        out.push(UsbDevice { vendor, product_id, product, no_driver });
    }
    // SAFETY: the list made above.
    unsafe { SetupDiDestroyDeviceInfoList(set) };
    out
}
