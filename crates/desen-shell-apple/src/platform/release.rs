//! The release check (09 §7.4) as every Apple shell carries it. The app
//! bundle names its registry (`DesenRegistry` in `Info.plist`, deployment
//! data outside the design); the build is that address with the
//! developer's bindings. The two requests go through an `NSURLSession`
//! client of their own, so their ids never meet the core's.

use std::cell::RefCell;

use desen_shell::update::{Build, Platform};
use desen_shell_native::driver::Driver;

use super::foundation::NSBundle;
use super::http::HttpClient;

/// The `Info.plist` key of the registry address.
pub const REGISTRY_KEY: &str = "DesenRegistry";

/// The build `bundle` is on `platform`, when it names a registry; a
/// registry without bindings, or an address that is no registry's, is a
/// problem.
pub fn build(
    bundle: &NSBundle,
    bindings: Option<&[u8]>,
    platform: Platform,
) -> Result<Option<Build>, String> {
    let Some(registry) = bundle.info_text(REGISTRY_KEY) else { return Ok(None) };
    let bindings = bindings.ok_or_else(|| format!("{REGISTRY_KEY} is set but the app has no bindings"))?;
    Build::new(&registry, bindings.to_vec(), platform).map(Some)
}

/// The release check's requests in flight.
#[derive(Default)]
pub struct Updates {
    client: RefCell<HttpClient>,
}

impl Updates {
    /// Sends the lookup once the session launched; nothing when the build
    /// asks no registry.
    pub fn start(&self, driver: &Driver, report: &dyn Fn(&str)) {
        if let Some(request) = driver.with_session(|s| s.update_start()).flatten() {
            self.send(request, report);
        }
    }

    /// Hands what arrived to the session, and sends what it asks next.
    pub fn pump(&self, driver: &Driver, report: &dyn Fn(&str)) {
        let responses = self.client.borrow_mut().take();
        for response in responses {
            let next = driver.with_session(|s| {
                let next = s.update_response(response);
                (next, s.take_problems())
            });
            let Some((next, problems)) = next else { continue };
            for problem in problems {
                report(&problem.0);
            }
            if let Some(request) = next {
                self.send(request, report);
            }
        }
    }

    /// Whether an answer is awaited.
    pub fn pending(&self) -> bool {
        self.client.borrow().pending()
    }

    /// Its client, for the development checks.
    #[cfg(feature = "native-tests")]
    pub fn client(&self) -> &RefCell<HttpClient> {
        &self.client
    }

    /// Ends the release check for good: nothing in flight or kept, nothing
    /// sent again. False while its client is borrowed: then nothing is
    /// closed, and the caller reports that as a failure.
    pub fn close(&self) -> bool {
        super::http::close_cell(&self.client)
    }

    fn send(&self, request: desen_frame::HttpRequest, report: &dyn Fn(&str)) {
        if let Err(error) = self.client.borrow_mut().send(request) {
            report(&format!("release check: {error}"));
        }
    }
}
