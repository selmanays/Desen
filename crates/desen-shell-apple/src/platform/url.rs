//! External URLs (09 §12.3): which ones a shell may hand to the system's
//! registered application.

use super::ffi::Object;
use super::foundation::NSString;
use super::objc::{ClassRef, Error, Id, Message, sel, send};

/// `source` as an `NSURL` when its scheme is one the language lets an app
/// open: HTTPS, mailto or tel.
pub fn checked(source: &str) -> Result<Id<Object>, Error> {
    let class = ClassRef::get(c"NSURL")?;
    let source = NSString::new(source)?;
    // SAFETY: URLWithString returns nil or a live autoreleased NSURL.
    let raw: *mut Object = unsafe { send(class.as_object(), sel!(c"URLWithString:"), (source.as_object(),)) };
    // SAFETY: nil or a live +0 NSURL, retained through its getter calls.
    let url = unsafe { Id::<Object>::retain(raw) }.ok_or(Error::Nil("external URL"))?;
    // SAFETY: NSURL.scheme returns nil or an autoreleased NSString.
    let scheme = unsafe { NSString::retained(send(url.as_object(), sel!(c"scheme"), ())) }
        .map(|scheme| scheme.to_string_lossy().to_ascii_lowercase());
    if !matches!(scheme.as_deref(), Some("https" | "mailto" | "tel")) {
        return Err(Error::Nil("external URLs require HTTPS, mailto or tel"));
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::super::objc::autoreleasepool;
    use super::*;

    #[test]
    fn external_url_schemes_follow_the_language_policy() {
        autoreleasepool(|| {
            for source in
                ["https://example.com", "HTTPS://example.com", "mailto:designer@example.com", "tel:+1234"]
            {
                assert!(checked(source).is_ok(), "{source}");
            }
            for source in ["http://example.com", "file:///tmp/file", "javascript:alert(1)", "relative"] {
                assert!(checked(source).is_err(), "{source}");
            }
        });
    }
}
