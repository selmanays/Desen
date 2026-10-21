//! External URLs use the system's registered application (09 §12.3).

use desen_shell_apple::platform::url::checked;

use super::ffi::{BOOL, Object};
use super::objc::{ClassRef, Error, MainThread, Message, bool_of, sel, send};

pub fn open(source: &str) -> Result<(), Error> {
    let _main = MainThread::get()?;
    let url = checked(source)?;
    let class = ClassRef::get(c"NSWorkspace")?;
    // SAFETY: sharedWorkspace is live for the process; openURL takes NSURL and
    // returns BOOL. The operating system selects the URL's registered handler.
    let opened = unsafe {
        let workspace: *mut Object = send(class.as_object(), sel!(c"sharedWorkspace"), ());
        send::<_, BOOL>(workspace, sel!(c"openURL:"), (url.as_object(),))
    };
    if bool_of(opened) { Ok(()) } else { Err(Error::Nil("NSWorkspace.openURL")) }
}
