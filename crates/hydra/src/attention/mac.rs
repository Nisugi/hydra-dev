//! A notification on macOS, from the user notification centre: shown as
//! Hydra's, with its icon, once the player has allowed it. macOS asks at
//! the first notification.
//!
//! **Shown while Hydra is in front.** macOS keeps quiet a notification
//! from the app the player is using unless that app says to show it; a
//! highlight mostly fires while its play window is in front, so Hydra
//! says to, through the centre's delegate.
//!
//! **Outside the app bundle** -- the bare program from the zip, or a build
//! run in place -- the centre is not there to ask, and the notification is
//! shown by `osascript` instead, as Script Editor's.

use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, define_class, msg_send};
use objc2_foundation::{NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification,
    UNNotificationPresentationOptions, UNNotificationRequest, UNUserNotificationCenter,
    UNUserNotificationCenterDelegate,
};

define_class!(
    /// The notification centre's delegate: a notification is shown while
    /// Hydra is the app in front, as when it is not.
    #[unsafe(super(NSObject))]
    #[name = "HydraNotificationShower"]
    struct Shower;

    unsafe impl NSObjectProtocol for Shower {}

    unsafe impl UNUserNotificationCenterDelegate for Shower {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            shown: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            shown
                .call((UNNotificationPresentationOptions::Banner
                    | UNNotificationPresentationOptions::List,));
        }
    }
);

/// What the centre has been told, on the attention thread that shows
/// every notification.
#[derive(Default)]
pub(super) struct Notifier {
    /// The centre, asked for leave and given its delegate, once.
    centre: Option<Retained<UNUserNotificationCenter>>,
    /// Outside an app bundle: `osascript` shows each one.
    unbundled: bool,
}

/// Each notification's own name, so none replaces another.
static NEXT: AtomicU64 = AtomicU64::new(0);

impl Notifier {
    /// Show `words` as a notification for `character`.
    pub(super) fn notify(&mut self, character: &str, words: &str) {
        let title = format!("Hydra: {character}");
        if self.unbundled {
            by_script(&title, words);
            return;
        }
        let Some(centre) = self.centre() else {
            self.unbundled = true;
            by_script(&title, words);
            return;
        };
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(&title));
        content.setBody(&NSString::from_str(words));
        let name = format!("hydra-{}", NEXT.fetch_add(1, Ordering::Relaxed));
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &NSString::from_str(&name),
            &content,
            None,
        );
        let said = RcBlock::new(|error: *mut NSError| {
            // SAFETY: the centre passes a valid error or null.
            if let Some(error) = unsafe { error.as_ref() } {
                eprintln!("[attention] notification not shown: {error}");
            }
        });
        centre.addNotificationRequest_withCompletionHandler(&request, Some(&said));
    }

    /// The notification centre, opened at the first notification: asked
    /// for leave to show them, and told to show them while Hydra is in
    /// front. `None` outside an app bundle, where there is none to ask.
    fn centre(&mut self) -> Option<&UNUserNotificationCenter> {
        if self.centre.is_none() {
            NSBundle::mainBundle().bundleIdentifier()?;
            let centre = UNUserNotificationCenter::currentNotificationCenter();
            let shower: Retained<Shower> = {
                let this = Shower::alloc().set_ivars(());
                // SAFETY: NSObject's own initialiser, on a fresh allocation.
                unsafe { msg_send![super(this), init] }
            };
            centre.setDelegate(Some(ProtocolObject::from_ref(&*shower)));
            // The centre holds its delegate weakly: kept for Hydra's life.
            std::mem::forget(shower);
            let answered = RcBlock::new(|allowed: Bool, error: *mut NSError| {
                // SAFETY: the centre passes a valid error or null.
                if let Some(error) = unsafe { error.as_ref() } {
                    eprintln!("[attention] notifications not allowed: {error}");
                } else if !allowed.as_bool() {
                    eprintln!("[attention] notifications are turned off for Hydra");
                }
            });
            centre.requestAuthorizationWithOptions_completionHandler(
                UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
                &answered,
            );
            self.centre = Some(centre);
        }
        self.centre.as_deref()
    }
}

/// `words` under `title` shown by `osascript`: its words passed as
/// arguments, never written into the script.
fn by_script(title: &str, words: &str) {
    let shown = Command::new("osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "display notification (item 2 of argv) with title (item 1 of argv)",
            "-e",
            "end run",
            title,
            words,
        ])
        .status();
    match shown {
        Ok(status) if status.success() => {}
        Ok(status) => eprintln!("[attention] notification not shown: osascript {status}"),
        Err(e) => eprintln!("[attention] notification not shown: {e}"),
    }
}
