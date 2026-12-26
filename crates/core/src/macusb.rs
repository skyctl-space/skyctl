//! The USB devices on the bus of a Mac, read from the IOKit registry (there is no `/sys/bus/usb`). Read only: nothing is opened. The drivers need it where
//! Linux reads sysfs: QHY's firmware upload, and the "a device of this maker is plugged in but its library did not load" warnings.

use std::ffi::{c_char, c_void, CStr};

/// One device on the bus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MacUsbDevice {
    pub vendor: u16,
    pub product: u16,
    /// The product string, empty when the device has none.
    pub name: String,
    /// Where it is plugged in (`locationID`): stays the same while it is in the same socket.
    pub location: u32,
    /// The registry entry's id: a new one each time the device enumerates, like Linux's `devnum`.
    pub entry: u64,
}

type CFRef = *const c_void;
type IoObject = u32;
const UTF8: u32 = 0x0800_0100;
const SINT32: isize = 3;

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    fn IOServiceGetMatchingServices(main_port: u32, matching: *mut c_void, existing: *mut IoObject) -> i32;
    fn IOIteratorNext(iterator: IoObject) -> IoObject;
    fn IORegistryEntryCreateCFProperty(entry: IoObject, key: CFRef, allocator: CFRef, options: u32) -> CFRef;
    fn IORegistryEntryGetRegistryEntryID(entry: IoObject, id: *mut u64) -> i32;
    fn IOObjectRelease(object: IoObject) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFStringCreateWithCString(allocator: CFRef, s: *const c_char, encoding: u32) -> CFRef;
    fn CFStringGetCString(s: CFRef, buffer: *mut c_char, size: isize, encoding: u32) -> u8;
    fn CFNumberGetValue(number: CFRef, kind: isize, value: *mut c_void) -> u8;
    fn CFGetTypeID(object: CFRef) -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFRelease(object: CFRef);
}

/// A property of a registry entry, released on drop.
struct Property(CFRef);

impl Property {
    fn of(entry: IoObject, key: &CStr) -> Option<Property> {
        // SAFETY: a constant NUL-terminated key; the string is released after use and the property by `Drop` (both are "Create" results).
        unsafe {
            let k = CFStringCreateWithCString(std::ptr::null(), key.as_ptr(), UTF8);
            if k.is_null() {
                return None;
            }
            let v = IORegistryEntryCreateCFProperty(entry, k, std::ptr::null(), 0);
            CFRelease(k);
            (!v.is_null()).then(|| Property(v))
        }
    }

    fn number(&self) -> Option<u32> {
        let mut v: i32 = 0;
        // SAFETY: the type is checked before the value is read into an i32, the kind asked for.
        unsafe { (CFGetTypeID(self.0) == CFNumberGetTypeID() && CFNumberGetValue(self.0, SINT32, (&mut v as *mut i32).cast()) != 0).then_some(v as u32) }
    }

    fn string(&self) -> Option<String> {
        let mut buf = [0 as c_char; 256];
        // SAFETY: the type is checked; CFString writes at most `size` bytes, NUL included.
        unsafe {
            (CFGetTypeID(self.0) == CFStringGetTypeID() && CFStringGetCString(self.0, buf.as_mut_ptr(), buf.len() as isize, UTF8) != 0)
                .then(|| CStr::from_ptr(buf.as_ptr()).to_string_lossy().trim().to_string())
        }
    }
}

impl Drop for Property {
    fn drop(&mut self) {
        // SAFETY: owned by this value.
        unsafe { CFRelease(self.0) }
    }
}

/// Every USB device on the bus, hubs included. Empty when the registry cannot be read.
pub fn devices() -> Vec<MacUsbDevice> {
    let mut out = vec![];
    let mut iterator: IoObject = 0;
    // SAFETY: the matching dictionary is consumed by the call; port 0 is the default main port.
    let ok = unsafe {
        let matching = IOServiceMatching(c"IOUSBHostDevice".as_ptr());
        !matching.is_null() && IOServiceGetMatchingServices(0, matching, &mut iterator) == 0
    };
    if !ok {
        return out;
    }
    loop {
        // SAFETY: a live iterator; every object it gives is released below.
        let e = unsafe { IOIteratorNext(iterator) };
        if e == 0 {
            break;
        }
        let number = |k: &CStr| Property::of(e, k).and_then(|p| p.number());
        if let (Some(vendor), Some(product)) = (number(c"idVendor"), number(c"idProduct")) {
            let mut entry = 0u64;
            // SAFETY: `e` is live and `entry` is a u64 out-parameter.
            unsafe { IORegistryEntryGetRegistryEntryID(e, &mut entry) };
            let name = Property::of(e, c"USB Product Name").and_then(|p| p.string()).unwrap_or_default();
            out.push(MacUsbDevice { vendor: vendor as u16, product: product as u16, name, location: number(c"locationID").unwrap_or(0), entry });
        }
        // SAFETY: released once.
        unsafe { IOObjectRelease(e) };
    }
    // SAFETY: released once.
    unsafe { IOObjectRelease(iterator) };
    out.sort_by_key(|d| (d.location, d.entry));
    out
}

/// True when a device of this vendor is on the bus.
pub fn present(vendor: u16) -> bool {
    devices().iter().any(|d| d.vendor == vendor)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_registry_can_be_read() {
        // whatever is plugged in (a CI runner may have nothing): no crash, and every entry is complete
        for d in super::devices() {
            assert!(d.entry != 0, "{d:?}");
        }
    }
}
