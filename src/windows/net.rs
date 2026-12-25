//! HTTPS by Windows.

use std::ffi::c_void;

use windows::Win32::Networking::WinHttp::*;
use windows::core::{Error, HSTRING, PCWSTR, Result, w};

/// Closes what WinHTTP opened.
struct Handle(*mut c_void);

impl Handle {
    fn new(h: *mut c_void) -> Result<Self> {
        if h.is_null() { Err(Error::from_thread()) } else { Ok(Self(h)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

/// Windows' own HTTPS, with its proxy settings and certificates.
pub fn get(host: &str, path: &str) -> std::result::Result<Option<String>, String> {
    ask(host, path).map_err(|e| e.to_string())
}

fn ask(host: &str, path: &str) -> Result<Option<String>> {
    const MOST: usize = 6 << 20;
    unsafe {
        let none = PCWSTR::null();
        let session = Handle::new(WinHttpOpen(w!("lyrics/1"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, none, none, 0))?;
        WinHttpSetTimeouts(session.0, 6000, 6000, 6000, 12000)?;
        let server = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), 443, 0))?;
        let path = HSTRING::from(path);
        let request = WinHttpOpenRequest(server.0, w!("GET"), &path, none, none, std::ptr::null(), WINHTTP_FLAG_SECURE);
        let request = Handle::new(request)?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        let (mut status, mut size) = (0u32, 4u32);
        let what = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
        let to = Some((&raw mut status).cast());
        WinHttpQueryHeaders(request.0, what, none, to, &mut size, std::ptr::null_mut())?;
        if status == 404 {
            return Ok(None);
        }
        if status != 200 {
            return Err(Error::new(windows::Win32::Foundation::E_FAIL, format!("{host} answered {status}")));
        }
        let mut body = Vec::new();
        let mut part = vec![0u8; 16 << 10];
        loop {
            let mut got = 0;
            WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut got)?;
            if got == 0 || body.len() > MOST {
                break;
            }
            body.extend_from_slice(&part[..got as usize]);
        }
        Ok(Some(String::from_utf8_lossy(&body).into_owned()))
    }
}
