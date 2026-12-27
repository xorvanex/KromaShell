//! Shared WinHTTP HTTPS client helpers for external integrations.
//!
//! Keeps handles RAII-guarded, enforces `WINHTTP_FLAG_SECURE`, uses checked
//! byte accounting, and provides a single allocation-lean query encoder.

use std::{fs::OpenOptions, io::Write, path::Path};

use windows::{
    Win32::Networking::WinHttp::{
        INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
        WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
        WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders,
        WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    },
    core::{HSTRING, PCWSTR, w},
};

const AGENT: PCWSTR = w!("KromaShell (https://github.com/xorvanex/KromaShell)");
const STREAM_CHUNK: usize = 64 * 1024;

/// Closes a WinHTTP handle when dropped.
struct Handle(*mut core::ffi::c_void);

impl Handle {
    fn new(raw: *mut core::ffi::c_void) -> Option<Self> {
        (!raw.is_null()).then_some(Self(raw))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: The handle came from WinHTTP and is closed once.
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

/// Timeouts in milliseconds passed to `WinHttpSetTimeouts`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Timeouts {
    pub resolve: i32,
    pub connect: i32,
    pub send: i32,
    pub receive: i32,
}

impl Timeouts {
    pub const STANDARD: Self = Self {
        resolve: 10_000,
        connect: 10_000,
        send: 15_000,
        receive: 30_000,
    };

    pub const fn uniform(ms: i32) -> Self {
        Self {
            resolve: ms,
            connect: ms,
            send: ms,
            receive: ms.saturating_mul(2),
        }
    }
}

/// Opens a secure GET request and returns `(session, connection, request, http_status)`.
///
/// The caller keeps `session` and `connection` alive via the returned tuple.
unsafe fn open_get(
    host: &str,
    path: &str,
    timeouts: Timeouts,
) -> Result<(Handle, Handle, Handle, u32), String> {
    // SAFETY: Delegates with no custom headers.
    unsafe { open_get_with_headers(host, path, timeouts, "") }
}

/// Opens a secure GET request with optional extra CRLF-terminated headers.
unsafe fn open_get_with_headers(
    host: &str,
    path: &str,
    timeouts: Timeouts,
    headers: &str,
) -> Result<(Handle, Handle, Handle, u32), String> {
    let fail = || format!("could not reach {host}");
    let headers_w: Vec<u16> = headers.encode_utf16().collect();
    // SAFETY: Caller upholds plain WinHTTP usage; buffers outlive each call.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            AGENT,
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))
        .ok_or_else(fail)?;
        WinHttpSetTimeouts(
            session.0,
            timeouts.resolve,
            timeouts.connect,
            timeouts.send,
            timeouts.receive,
        )
        .map_err(|_| fail())?;
        let host_name = HSTRING::from(host);
        let connection = Handle::new(WinHttpConnect(
            session.0,
            &host_name,
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ))
        .ok_or_else(fail)?;
        let object = HSTRING::from(path);
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            &object,
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))
        .ok_or_else(fail)?;
        let header_slice = (!headers_w.is_empty()).then_some(headers_w.as_slice());
        WinHttpSendRequest(request.0, header_slice, None, 0, 0, 0).map_err(|_| fail())?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|_| fail())?;
        let mut status = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &raw mut size,
            std::ptr::null_mut(),
        )
        .map_err(|_| fail())?;
        Ok((session, connection, request, status))
    }
}

/// Fetches `https://host/path`, requiring HTTP 200 and at most `max` bytes.
pub(crate) fn get(host: &str, path: &str, max: usize) -> Result<Vec<u8>, String> {
    let fail = || format!("could not reach {host}");
    // SAFETY: Handles come from `open_get` and remain valid until dropped.
    unsafe {
        let (_session, _connection, request, status) = open_get(host, path, Timeouts::STANDARD)?;
        if status != 200 {
            return Err(format!("{host} answered {status}"));
        }
        read_all(&request, host, max).ok_or_else(fail)
    }
}

/// Fetches `https://host/path` returning `(status, body)` for status 200 or
/// `(status, Vec::new())` otherwise, or `None` on transport failure/overflow.
pub(crate) fn get_status(
    host: &str,
    path: &str,
    max: usize,
    timeout_ms: i32,
) -> Option<(u32, Vec<u8>)> {
    get_status_with_headers(host, path, max, timeout_ms, "")
}

/// Fetches `https://host/path` up to `max` bytes, returning `None` on non-200 or error.
pub fn get_large(host: &str, path: &str, max: usize) -> Option<Vec<u8>> {
    match get_status_with_headers(host, path, max, 10_000, "") {
        Some((200, body)) => Some(body),
        _ => None,
    }
}

/// Fetches `https://host/path` with optional CRLF-terminated headers.
pub(crate) fn get_status_with_headers(
    host: &str,
    path: &str,
    max: usize,
    timeout_ms: i32,
    headers: &str,
) -> Option<(u32, Vec<u8>)> {
    // SAFETY: Handles come from `open_get_with_headers` and remain valid until dropped.
    unsafe {
        let (_session, _connection, request, status) =
            open_get_with_headers(host, path, Timeouts::uniform(timeout_ms), headers).ok()?;
        if status != 200 {
            return Some((status, Vec::new()));
        }
        Some((200, read_all(&request, host, max)?))
    }
}

/// Reads the full response body up to `max` bytes.
unsafe fn read_all(request: &Handle, _host: &str, max: usize) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    // SAFETY: `request` is an active WinHTTP request handle with response received.
    unsafe {
        loop {
            let mut available = 0u32;
            WinHttpQueryDataAvailable(request.0, &raw mut available).ok()?;
            if available == 0 {
                break;
            }
            let start = body.len();
            let next = start.checked_add(available as usize)?;
            if next > max {
                return None;
            }
            body.resize(next, 0);
            let mut read = 0u32;
            WinHttpReadData(
                request.0,
                body[start..].as_mut_ptr().cast(),
                available,
                &raw mut read,
            )
            .ok()?;
            body.truncate(start + read as usize);
        }
    }
    Some(body)
}

/// Streams `https://host/path` directly to `dest` on disk, enforcing `max` bytes.
pub(crate) fn download(host: &str, path: &str, dest: &Path, max: u64) -> Result<u64, String> {
    let fail = || format!("could not reach {host}");
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)
        .map_err(|e| e.to_string())?;
    let result = (|| {
        // SAFETY: Handles come from `open_get` and remain valid until dropped.
        unsafe {
            let (_session, _connection, request, status) =
                open_get(host, path, Timeouts::STANDARD)?;
            if status != 200 {
                return Err(format!("{host} answered {status}"));
            }
            let mut buf = vec![0u8; STREAM_CHUNK];
            let mut total = 0u64;
            loop {
                let mut available = 0u32;
                WinHttpQueryDataAvailable(request.0, &raw mut available).map_err(|_| fail())?;
                if available == 0 {
                    break;
                }
                let mut remaining = available as usize;
                while remaining > 0 {
                    let want = remaining.min(buf.len()) as u32;
                    let mut read = 0u32;
                    WinHttpReadData(request.0, buf.as_mut_ptr().cast(), want, &raw mut read)
                        .map_err(|_| fail())?;
                    if read == 0 {
                        file.flush().map_err(|e| e.to_string())?;
                        return Ok(total);
                    }
                    total = total
                        .checked_add(u64::from(read))
                        .ok_or_else(|| format!("{host} sent too much"))?;
                    if total > max {
                        return Err(format!("{host} sent too much"));
                    }
                    file.write_all(&buf[..read as usize])
                        .map_err(|e| e.to_string())?;
                    remaining -= read as usize;
                }
            }
            file.flush().map_err(|e| e.to_string())?;
            Ok(total)
        }
    })();
    drop(file);
    if result.is_err() {
        let _ = std::fs::remove_file(dest);
    }
    result
}

/// Percent-encodes a URL query value without per-byte `format!` allocations.
pub(crate) fn percent_encode(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0f) as usize] as char);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encode_escapes_reserved_and_utf8_bytes() {
        assert_eq!(percent_encode("abc-123_~."), "abc-123_~.");
        assert_eq!(percent_encode("a b&c=d"), "a%20b%26c%3Dd");
        assert_eq!(percent_encode("café"), "caf%C3%A9");
    }
}
