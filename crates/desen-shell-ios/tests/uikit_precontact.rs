//! Owning native main-thread check; no Simulator boot/install or window.
//! A real UIDragInteraction must listen before it sees the first contact.
#![allow(clippy::print_stdout, clippy::panic)]

#[cfg(target_os = "ios")]
fn main() {
    use desen_shell_ios::platform::objc::{MainThread, autoreleasepool};
    use desen_shell_ios::platform::view::native_drag_precontact;
    let mt = MainThread::get().unwrap_or_else(|error| panic!("UIKit main thread: {error}"));
    autoreleasepool(|| {
        let actual = native_drag_precontact(mt)
            .unwrap_or_else(|error| panic!("real UIKit interaction construction: {error}"));
        assert!(actual.attached, "the real interaction belongs to the real DesenView: {actual:?}");
        assert!(actual.delegate, "the actual registered view is the UIKit delegate: {actual:?}");
        assert!(actual.simultaneous, "the ordinary simultaneous-lift policy remains enabled: {actual:?}");
        assert!(
            actual.enabled,
            "UIKit must receive the first contact before a Core offer exists: {actual:?}"
        );
        let pending = desen_shell_ios::platform::view::native_drag_provider_phase_zero(mt)
            .unwrap_or_else(|error| panic!("actual pending NSItemProvider callback: {error}"));
        assert!(pending.data.is_none(), "a phase0 provider exposed real UTF8 data: {pending:?}");
        assert!(pending.error, "the real phase0 provider must refuse its load: {pending:?}");
        assert_eq!(pending.phase, 0, "the neutral check cannot grant Core/OS admission");
        println!("uikit_precontact: ok (actual isEnabled before first contact; no transfer claimed)");
    });
}

#[cfg(not(target_os = "ios"))]
fn main() {}
