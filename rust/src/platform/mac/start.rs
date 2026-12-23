//! The Mac's side of `start::System`. Window thread.

use std::path::Path;

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_app_kit::NSWorkspace;
use objc2_application_services::{
    AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt,
};
use objc2_core_foundation::{CFBoolean, CFDictionary};
use objc2_foundation::{NSBundle, NSError, NSProcessInfo, NSString, NSURL, ns_string};

use crate::start::{LoginItem, System};

// Loads `SMAppService`, which is asked for by name below.
#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}

/// The system itself. Login items go through `SMAppService`; outside an `.app` bundle, and before macOS 13,
/// they are `NotAvailable`.
pub fn start_system() -> Box<dyn System> {
    Box::new(MacSystem)
}

struct MacSystem;

impl System for MacSystem {
    fn may_read_other_apps(&self) -> bool {
        // SAFETY: a plain question about this process.
        unsafe { AXIsProcessTrusted() }
    }
    fn bundle_name(&self) -> Option<String> {
        running_bundle()?
            .objectForInfoDictionaryKey(ns_string!("CFBundleName"))?
            .downcast::<NSString>()
            .ok()
            .map(|name| name.to_string())
    }
    fn ask_for_permission(&self) {
        // SAFETY: a constant that the system sets before any of our code runs.
        let prompt = unsafe { kAXTrustedCheckOptionPrompt };
        let options = CFDictionary::from_slices(&[prompt], &[CFBoolean::new(true)]);
        // SAFETY: the documented key with a Boolean.
        unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) };
    }
    fn open_permission_page(&self) {
        let address = ns_string!(
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
        );
        if let Some(url) = NSURL::URLWithString(address) {
            NSWorkspace::sharedWorkspace().openURL(&url);
        }
    }
    fn login_item(&self) -> LoginItem {
        let Some(service) = main_app_service() else {
            return LoginItem::NotAvailable;
        };
        // SAFETY: `status` of `SMAppService` is an `NSInteger`.
        let status: isize = unsafe { msg_send![&*service, status] };
        // SMAppServiceStatus: not registered 0, enabled 1, requires approval 2, not found 3. An app that
        // was never registered can say "not found", so that is off too.
        match status {
            1 => LoginItem::On,
            2 => LoginItem::NeedsApproval,
            _ => LoginItem::Off,
        }
    }
    fn set_login_item(&self, on: bool) -> Result<(), String> {
        let service = main_app_service().ok_or("not available")?;
        // SAFETY: both methods of `SMAppService` take only the error's address and return a BOOL.
        let done: Result<(), Retained<NSError>> = unsafe {
            if on {
                msg_send![&*service, registerAndReturnError: _]
            } else {
                msg_send![&*service, unregisterAndReturnError: _]
            }
        };
        done.map_err(|error| error.localizedDescription().to_string())
    }
    fn os_version(&self) -> String {
        NSProcessInfo::processInfo()
            .operatingSystemVersionString()
            .to_string()
    }
    fn can_share_diagnostics(&self) -> bool {
        true
    }
    fn copy_text(&self, text: &str) -> bool {
        super::clipboard::set_text(text, false).is_ok()
    }
    fn open_folder(&self, folder: &Path) -> bool {
        let Some(folder) = folder.to_str() else {
            return false;
        };
        let url = NSURL::fileURLWithPath(&NSString::from_str(folder));
        NSWorkspace::sharedWorkspace().openURL(&url)
    }
}

/// `SMAppService.mainApp`. None outside an `.app` bundle, so that a build run from the terminal never
/// becomes a login item, and on a macOS without the class.
fn main_app_service() -> Option<Retained<AnyObject>> {
    running_bundle()?;
    let class = AnyClass::get(c"SMAppService")?;
    // SAFETY: a class method that returns an object.
    unsafe { msg_send![class, mainAppService] }
}

/// The `.app` bundle that this program runs from. None for a build run from the terminal.
fn running_bundle() -> Option<Retained<NSBundle>> {
    let bundle = NSBundle::mainBundle();
    bundle
        .bundlePath()
        .to_string()
        .ends_with(".app")
        .then_some(bundle)
}
