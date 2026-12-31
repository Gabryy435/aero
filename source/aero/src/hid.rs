//! Windows device inventory and bounded HID report transfers, shared by the keyboard and
//! mouse modules. It never decides what to send: each protocol module owns its commands.

use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::ptr::{null, null_mut};
use std::time::Instant;

const CR_BUFFER_SMALL: u32 = 0x1a;
const PRESENT_BY_ENUMERATOR: u32 = 0x101;
const DEVPROP_TYPE_GUID: u32 = 13;
const FILE_FLAG_OVERLAPPED: u32 = 0x40000000;
const ERROR_IO_PENDING: i32 = 997;

#[repr(C)]
#[derive(Default)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C)]
struct PropertyKey {
    format: Guid,
    id: u32,
}

#[repr(C)]
struct Overlapped {
    internal: usize,
    transferred: usize,
    offset: [u32; 2],
    event: RawHandle,
}

#[link(name = "cfgmgr32")]
unsafe extern "system" {
    fn CM_Get_Device_ID_List_SizeW(len: *mut u32, filter: *const u16, flags: u32) -> u32;
    fn CM_Get_Device_ID_ListW(filter: *const u16, buf: *mut u16, len: u32, flags: u32) -> u32;
    fn CM_Locate_DevNodeW(node: *mut u32, instance: *mut u16, flags: u32) -> u32;
    fn CM_Get_Parent(parent: *mut u32, child: u32, flags: u32) -> u32;
    fn CM_Get_DevNode_PropertyW(
        node: u32,
        key: *const PropertyKey,
        kind: *mut u32,
        buf: *mut u8,
        len: *mut u32,
        flags: u32,
    ) -> u32;
    fn CM_Get_Device_Interface_List_SizeW(
        len: *mut u32,
        guid: *const Guid,
        id: *const u16,
        flags: u32,
    ) -> u32;
    fn CM_Get_Device_Interface_ListW(
        guid: *const Guid,
        id: *const u16,
        buf: *mut u16,
        len: u32,
        flags: u32,
    ) -> u32;
}

#[link(name = "hid")]
unsafe extern "system" {
    fn HidD_GetHidGuid(guid: *mut Guid);
    fn HidD_GetPreparsedData(handle: RawHandle, parsed: *mut *mut c_void) -> u8;
    fn HidD_FreePreparsedData(parsed: *mut c_void) -> u8;
    fn HidP_GetCaps(parsed: *const c_void, caps: *mut [u16; 32]) -> i32;
    fn HidD_FlushQueue(handle: RawHandle) -> u8;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateEventW(
        attr: *const c_void,
        manual_reset: i32,
        initial: i32,
        name: *const u16,
    ) -> RawHandle;
    fn WaitForSingleObject(handle: RawHandle, timeout_ms: u32) -> u32;
    fn WriteFile(
        handle: RawHandle,
        buf: *const u8,
        len: u32,
        n: *mut u32,
        ov: *mut Overlapped,
    ) -> i32;
    fn ReadFile(handle: RawHandle, buf: *mut u8, len: u32, n: *mut u32, ov: *mut Overlapped)
    -> i32;
    fn GetOverlappedResult(handle: RawHandle, ov: *mut Overlapped, n: *mut u32, wait: i32) -> i32;
    fn CancelIoEx(handle: RawHandle, ov: *const Overlapped) -> i32;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

// Config Manager returns UTF-16 MULTI_SZ. Hotplug can resize it in between calls.
fn query_list(
    size: impl Fn(&mut u32) -> u32,
    fill: impl Fn(*mut u16, u32) -> u32,
) -> Result<Vec<String>, String> {
    for _ in 0..3 {
        let mut len = 0;
        if size(&mut len) != 0 || len > 8 * 1024 * 1024 {
            return Err("error".into());
        }
        if len <= 1 {
            return Ok(Vec::new());
        }
        let mut buf = vec![0u16; len as usize];
        match fill(buf.as_mut_ptr(), len) {
            0 => {
                return buf
                    .split(|&v| v == 0)
                    .take_while(|part| !part.is_empty())
                    .map(|s| String::from_utf16(s).map_err(|_| "error".to_string()))
                    .collect();
            }
            CR_BUFFER_SMALL => continue,
            _ => break,
        }
    }
    Err("error".into())
}

/// Present devices on a bus whose instance ID starts with the prefix, in a stable order.
pub fn instances(bus: &str, prefix: &str) -> Result<Vec<String>, String> {
    let enumerator = wide(bus);
    let mut ids = query_list(
        |len| unsafe {
            CM_Get_Device_ID_List_SizeW(len, enumerator.as_ptr(), PRESENT_BY_ENUMERATOR)
        },
        |buf, len| unsafe {
            CM_Get_Device_ID_ListW(enumerator.as_ptr(), buf, len, PRESENT_BY_ENUMERATOR)
        },
    )?;
    ids.retain(|id| {
        id.len() > prefix.len()
            && id
                .get(..prefix.len())
                .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
    });
    ids.sort_unstable();
    Ok(ids)
}

pub fn node(id: &str) -> Result<u32, String> {
    let mut value = 0;
    if unsafe { CM_Locate_DevNodeW(&mut value, wide(id).as_mut_ptr(), 0) } != 0 {
        return Err("disconnected".into());
    }
    Ok(value)
}

pub fn parent_of(child: u32) -> Option<u32> {
    let mut parent = 0;
    (unsafe { CM_Get_Parent(&mut parent, child, 0) } == 0).then_some(parent)
}

/// Paths of the HID interfaces that belong to a device instance.
pub fn interface_paths(instance: &str) -> Result<Vec<String>, String> {
    let mut guid = Guid::default();
    unsafe { HidD_GetHidGuid(&mut guid) };
    let name = wide(instance);
    query_list(
        |len| unsafe { CM_Get_Device_Interface_List_SizeW(len, &guid, name.as_ptr(), 0) },
        |buf, len| unsafe { CM_Get_Device_Interface_ListW(&guid, name.as_ptr(), buf, len, 0) },
    )
}

/// Windows groups all the interfaces of one physical product under one container.
pub fn container_id(instance: &str) -> Option<String> {
    let key = PropertyKey {
        format: Guid {
            data1: 0x8c7ed206,
            data2: 0x3f8a,
            data3: 0x4827,
            data4: [0xb3, 0xab, 0xae, 0x9e, 0x1f, 0xae, 0xfc, 0x6c],
        },
        id: 2,
    };
    let (mut kind, mut raw, mut len) = (0, [0u8; 16], 16);
    let node = node(instance).ok()?;
    let status =
        unsafe { CM_Get_DevNode_PropertyW(node, &key, &mut kind, raw.as_mut_ptr(), &mut len, 0) };
    if status != 0 || kind != DEVPROP_TYPE_GUID || len != 16 {
        return None;
    }
    let tail: String = raw[10..].iter().map(|v| format!("{v:02x}")).collect();
    Some(format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{tail}",
        u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]),
        u16::from_le_bytes([raw[4], raw[5]]),
        u16::from_le_bytes([raw[6], raw[7]]),
        raw[8],
        raw[9],
    ))
}

pub fn open(path: &str) -> Result<File, String> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(3)
        .custom_flags(FILE_FLAG_OVERLAPPED)
        .open(path)
        .map_err(|e| {
            match e.raw_os_error() {
                Some(2 | 1167) => "disconnected",
                Some(5 | 32) => "busy",
                _ => "error",
            }
            .into()
        })
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Caps {
    pub usage: u16,
    pub page: u16,
    pub input: usize,
    pub output: usize,
}

pub fn caps(file: &File) -> Option<Caps> {
    let mut parsed = null_mut();
    let mut raw = [0u16; 32];
    if unsafe { HidD_GetPreparsedData(file.as_raw_handle(), &mut parsed) } == 0 {
        return None;
    }
    // HIDP_CAPS starts with usage, page, input and output lengths.
    let status = unsafe { HidP_GetCaps(parsed, &mut raw) };
    unsafe { HidD_FreePreparsedData(parsed) };
    (status >= 0).then_some(Caps {
        usage: raw[0],
        page: raw[1],
        input: raw[2].into(),
        output: raw[3].into(),
    })
}

/// Discard replies already queued on this handle, so they can't confirm a new command.
pub fn flush(file: &File) -> Result<(), String> {
    if unsafe { HidD_FlushQueue(file.as_raw_handle()) } == 0 {
        return Err("error".into());
    }
    Ok(())
}

/// One bounded report transfer. Returns the number of bytes moved.
pub fn transfer(
    file: &File,
    report: &mut [u8],
    write: bool,
    deadline: Instant,
) -> Result<usize, String> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err("noAck".into());
    }
    let handle = file.as_raw_handle();
    let event = unsafe { CreateEventW(null(), 1, 0, null()) };
    if event.is_null() {
        return Err("error".into());
    }
    let _owned_event = unsafe { OwnedHandle::from_raw_handle(event) };
    let mut op = Overlapped {
        internal: 0,
        transferred: 0,
        offset: [0; 2],
        event,
    };
    let mut count = 0;
    // Neither the report nor the OVERLAPPED may move or be dropped until the transfer
    // completes. Cancellation also requires waiting for the terminal I/O result.
    unsafe {
        let immediate = if write {
            WriteFile(
                handle,
                report.as_ptr(),
                report.len() as u32,
                null_mut(),
                &mut op,
            )
        } else {
            ReadFile(
                handle,
                report.as_mut_ptr(),
                report.len() as u32,
                null_mut(),
                &mut op,
            )
        };
        if immediate == 0 {
            if io::Error::last_os_error().raw_os_error() != Some(ERROR_IO_PENDING) {
                return Err("disconnected".into());
            }
            if WaitForSingleObject(event, left.as_millis().max(1) as u32) != 0 {
                CancelIoEx(handle, &op);
                GetOverlappedResult(handle, &mut op, &mut count, 1);
                return Err("noAck".into());
            }
        }
        if GetOverlappedResult(handle, &mut op, &mut count, 1) == 0 {
            return Err("noAck".into());
        }
    }
    Ok(count as usize)
}

/// Interrompe le letture in attesa su questo canale, da un altro thread.
pub fn annulla(file: &File) {
    unsafe { CancelIoEx(file.as_raw_handle(), null()) };
}
