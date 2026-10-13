//! libcurl's stable C ABI. macOS supplies libcurl with the OS; Linux may
//! provide `libcurl.so.4`. No executable, package manager or Node host is used.

use std::ffi::{CStr, CString, c_char, c_int, c_long, c_void};
use std::ptr;
use std::sync::OnceLock;

use crate::distribution::{RESPONSE_LIMIT, Request, Response};

type EasyInit = unsafe extern "C" fn() -> *mut c_void;
type EasyCleanup = unsafe extern "C" fn(*mut c_void);
type EasySetopt = unsafe extern "C" fn(*mut c_void, c_int, ...) -> c_int;
type EasyPerform = unsafe extern "C" fn(*mut c_void) -> c_int;
type EasyGetinfo = unsafe extern "C" fn(*mut c_void, c_int, ...) -> c_int;
type SlistAppend = unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void;
type SlistFree = unsafe extern "C" fn(*mut c_void);
type Strerror = unsafe extern "C" fn(c_int) -> *const c_char;

#[cfg_attr(target_os = "linux", link(name = "dl"))]
unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

struct Api {
    init: EasyInit,
    cleanup: EasyCleanup,
    setopt: EasySetopt,
    perform: EasyPerform,
    getinfo: EasyGetinfo,
    append: SlistAppend,
    free: SlistFree,
    strerror: Strerror,
}

fn api() -> Result<&'static Api, String> {
    static API: OnceLock<Result<Api, String>> = OnceLock::new();
    API.get_or_init(|| {
        #[cfg(target_os = "macos")]
        let names = [c"/usr/lib/libcurl.dylib"];
        #[cfg(target_os = "linux")]
        let names = [c"libcurl.so.4"];
        let mut library = ptr::null_mut();
        for name in names {
            // SAFETY: the constant path is NUL-terminated. RTLD_NOW resolves
            // all symbols; the OS library handle is kept for process lifetime.
            library = unsafe { dlopen(name.as_ptr(), 2) };
            if !library.is_null() { break; }
        }
        if library.is_null() {
            return Err("HTTPS registry transport requires the system libcurl provider; it is unavailable on this platform".into());
        }
        fn symbol(library: *mut c_void, name: &CStr) -> Result<*mut c_void, String> {
            // SAFETY: library is a successful dlopen handle and name is a
            // NUL-terminated symbol. The library is never unloaded.
            let symbol = unsafe { dlsym(library, name.as_ptr()) };
            if symbol.is_null() { Err("system libcurl has an incomplete API".into()) }
            else { Ok(symbol) }
        }
        // SAFETY: these exported names have the signatures declared by the
        // stable libcurl C API. Every lookup is checked before conversion.
        let api = unsafe {
            Api {
                init: std::mem::transmute::<*mut c_void, EasyInit>(symbol(library, c"curl_easy_init")?),
                cleanup: std::mem::transmute::<*mut c_void, EasyCleanup>(symbol(library, c"curl_easy_cleanup")?),
                setopt: std::mem::transmute::<*mut c_void, EasySetopt>(symbol(library, c"curl_easy_setopt")?),
                perform: std::mem::transmute::<*mut c_void, EasyPerform>(symbol(library, c"curl_easy_perform")?),
                getinfo: std::mem::transmute::<*mut c_void, EasyGetinfo>(symbol(library, c"curl_easy_getinfo")?),
                append: std::mem::transmute::<*mut c_void, SlistAppend>(symbol(library, c"curl_slist_append")?),
                free: std::mem::transmute::<*mut c_void, SlistFree>(symbol(library, c"curl_slist_free_all")?),
                strerror: std::mem::transmute::<*mut c_void, Strerror>(symbol(library, c"curl_easy_strerror")?),
            }
        };
        type GlobalInit = unsafe extern "C" fn(c_long) -> c_int;
        // SAFETY: the symbol has the documented curl_global_init signature,
        // and OnceLock serializes this process's one initialization.
        let init = unsafe { std::mem::transmute::<*mut c_void, GlobalInit>(symbol(library, c"curl_global_init")?) };
        // SAFETY: CURL_GLOBAL_DEFAULT (3) initializes SSL and platform state.
        if unsafe { init(3) } != 0 { return Err("cannot initialize system HTTPS transport".into()); }
        Ok(api)
    }).as_ref().map_err(Clone::clone)
}

struct Session<'a> {
    api: &'a Api,
    easy: *mut c_void,
    headers: *mut c_void,
    body: Box<Body>,
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        // SAFETY: each allocation belongs to this session and is freed once,
        // after curl_easy_perform has returned and callbacks are finished.
        unsafe {
            (self.api.cleanup)(self.easy);
            (self.api.free)(self.headers);
        }
    }
}

struct Body {
    bytes: Vec<u8>,
    headers: usize,
    too_large: bool,
}

unsafe extern "C" fn receive(data: *mut c_char, size: usize, count: usize, context: *mut c_void) -> usize {
    let Some(length) = size.checked_mul(count) else { return 0 };
    // SAFETY: CURLOPT_WRITEDATA is the live, uniquely borrowed Body for the
    // duration of synchronous curl_easy_perform. libcurl owns `length` bytes.
    let body = unsafe { &mut *context.cast::<Body>() };
    if length > RESPONSE_LIMIT - body.bytes.len() {
        body.too_large = true;
        return 0;
    }
    if length != 0 {
        // SAFETY: the C callback provides exactly length readable bytes;
        // they are copied before the callback returns.
        body.bytes.extend_from_slice(unsafe { std::slice::from_raw_parts(data.cast::<u8>(), length) });
    }
    length
}

unsafe extern "C" fn header(_data: *mut c_char, size: usize, count: usize, context: *mut c_void) -> usize {
    let Some(length) = size.checked_mul(count) else { return 0 };
    // SAFETY: CURLOPT_HEADERDATA is the same Body, and callbacks are serial
    // in the one synchronous curl_easy_perform call.
    let body = unsafe { &mut *context.cast::<Body>() };
    if length > 64 * 1024 - body.headers {
        return 0;
    }
    body.headers += length;
    length
}

pub fn send(request: &Request) -> Result<Response, String> {
    let api = api()?;
    let url = CString::new(request.url.as_str()).map_err(|_| "invalid registry URL")?;
    // SAFETY: libcurl is initialized and returns a new exclusively owned
    // handle or null. No handle is used by more than one thread.
    let easy = unsafe { (api.init)() };
    if easy.is_null() {
        return Err("cannot create HTTPS registry request".into());
    }
    let mut session = Session {
        api,
        easy,
        headers: ptr::null_mut(),
        body: Box::new(Body { bytes: Vec::new(), headers: 0, too_large: false }),
    };
    let context = (session.body.as_mut() as *mut Body).cast::<c_void>();
    let checked =
        |code| if code == 0 { Ok(()) } else { Err("cannot configure system HTTPS transport".to_string()) };
    // SAFETY: option numbers and argument types are libcurl's stable ABI:
    // strings/object pointers (10000+n), callbacks (20000+n), C longs (n).
    // All referenced memory remains live until perform and cleanup finish.
    unsafe {
        checked((api.setopt)(easy, 10002, url.as_ptr()))?; // CURLOPT_URL
        checked((api.setopt)(
            easy,
            20011,
            receive as unsafe extern "C" fn(*mut c_char, usize, usize, *mut c_void) -> usize,
        ))?;
        checked((api.setopt)(easy, 10001, context))?; // CURLOPT_WRITEDATA
        checked((api.setopt)(
            easy,
            20079,
            header as unsafe extern "C" fn(*mut c_char, usize, usize, *mut c_void) -> usize,
        ))?;
        checked((api.setopt)(easy, 10029, context))?; // CURLOPT_HEADERDATA
        checked((api.setopt)(easy, 155, 30000 as c_long))?; // CURLOPT_TIMEOUT_MS
        checked((api.setopt)(easy, 99, 1 as c_long))?; // CURLOPT_NOSIGNAL
        checked((api.setopt)(easy, 52, 0 as c_long))?; // CURLOPT_FOLLOWLOCATION
        checked((api.setopt)(easy, 181, 2 as c_long))?; // CURLOPT_PROTOCOLS: HTTPS
        checked((api.setopt)(easy, 64, 1 as c_long))?; // CURLOPT_SSL_VERIFYPEER
        checked((api.setopt)(easy, 81, 2 as c_long))?; // CURLOPT_SSL_VERIFYHOST
        checked((api.setopt)(easy, 51, 0 as c_long))?; // CURLOPT_NETRC: IGNORE
    }
    let mut headers = vec![CString::new("Accept: application/json").map_err(|error| error.to_string())?];
    if request.body.is_some() {
        headers.push(CString::new("Content-Type: application/json").map_err(|error| error.to_string())?);
        headers.push(CString::new("Expect:").map_err(|error| error.to_string())?);
    }
    if let Some(token) = &request.token {
        if token.bytes().any(|byte| byte <= 0x20 || byte == 0x7f) {
            return Err("invalid registry token".into());
        }
        headers.push(
            CString::new(format!("Authorization: Bearer {token}")).map_err(|_| "invalid registry token")?,
        );
    }
    for text in &headers {
        // SAFETY: append copies the NUL-terminated header into its owned list;
        // the old list remains valid if allocation fails.
        let next = unsafe { (api.append)(session.headers, text.as_ptr()) };
        if next.is_null() {
            return Err("cannot allocate registry request headers".into());
        }
        session.headers = next;
    }
    // SAFETY: this session owns the header list until cleanup.
    checked(unsafe { (api.setopt)(easy, 10023, session.headers) })?;
    if let Some(text) = &request.body {
        let length = c_long::try_from(text.len()).map_err(|_| "registry request too large")?;
        // SAFETY: POSTFIELDSIZE is a C long; POSTFIELDS points at the live
        // String for the entire synchronous transfer. An explicit length
        // permits embedded NUL and prevents C-string overreads.
        unsafe {
            checked((api.setopt)(easy, 60, length))?;
            checked((api.setopt)(easy, 10015, text.as_ptr().cast::<c_char>()))?;
        }
    }
    // SAFETY: the configured handle, callback context and request data are
    // live and exclusive until this synchronous call returns.
    let result = unsafe { (api.perform)(easy) };
    if session.body.too_large {
        return Err("registry response too large".into());
    }
    if result != 0 {
        // SAFETY: curl_easy_strerror returns a static NUL-terminated string.
        let error = unsafe { CStr::from_ptr((api.strerror)(result)) }.to_string_lossy();
        return Err(format!("HTTPS registry request failed: {error}"));
    }
    let mut status: c_long = 0;
    // SAFETY: CURLINFO_RESPONSE_CODE is a C long output; status points at
    // writable storage, and the transfer is complete.
    checked(unsafe { (api.getinfo)(easy, 0x200002, &mut status as *mut c_long) })?;
    let status = u16::try_from(status).map_err(|_| "invalid registry HTTP status")?;
    Ok(Response { status, body: std::mem::take(&mut session.body.bytes) })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn macos_uses_its_system_tls_provider() {
        #[cfg(target_os = "macos")]
        assert!(api().is_ok());
    }
}
