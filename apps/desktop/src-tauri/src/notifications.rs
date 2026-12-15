//! Reminders as system notifications (PRD §9). A click has to reach the page, which shows the event, so this uses each
//! system's own notifications: Tauri's plugin shows one on a computer but doesn't say when it's clicked.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::{Desktop, lock};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Reminder {
    /// Goes back to the page when the notification is clicked.
    pub id: String,
    pub title: String,
    pub body: String,
}

/// Shows `reminder`. A headless run only notes it for the checks, and never asks for permission.
pub fn show(app: &AppHandle, reminder: Reminder) {
    let desktop = app.state::<Desktop>();
    if desktop.headless {
        lock(&desktop.log).notifications.push(reminder);
    } else {
        system::show(app, &reminder);
    }
}

/// Gets clicks on notifications delivered to `app`. Asks for nothing.
pub fn listen(app: &AppHandle) {
    if !app.state::<Desktop>().headless {
        system::listen(app);
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::{AppHandle, Reminder};
    use block2::{DynBlock, RcBlock};
    use objc2::rc::Retained;
    use objc2::runtime::{Bool, ProtocolObject};
    use objc2::{AnyThread, DefinedClass, define_class, msg_send};
    use objc2_foundation::{NSBundle, NSError, NSObject, NSObjectProtocol, NSString};
    use objc2_user_notifications::{
        UNAuthorizationOptions, UNMutableNotificationContent, UNNotification,
        UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
        UNNotificationSound, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
    };

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and there is no Drop.
        #[unsafe(super(NSObject))]
        #[name = "DaybirdNotificationDelegate"]
        #[ivars = AppHandle]
        struct Delegate;

        unsafe impl NSObjectProtocol for Delegate {}

        unsafe impl UNUserNotificationCenterDelegate for Delegate {
            /// With Daybird in front, the system shows nothing unless the app says so.
            #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
            fn will_present(
                &self,
                _center: &UNUserNotificationCenter,
                _notification: &UNNotification,
                done: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
            ) {
                use UNNotificationPresentationOptions as Show;
                done.call((Show::Banner | Show::List | Show::Sound,));
            }

            #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
            fn clicked(
                &self,
                _center: &UNUserNotificationCenter,
                response: &UNNotificationResponse,
                done: &DynBlock<dyn Fn()>,
            ) {
                let id = response.notification().request().identifier().to_string();
                let app = self.ivars().clone();
                let on_main = app.clone();
                if let Err(e) = app.run_on_main_thread(move || crate::notification_clicked(&on_main, &id)) {
                    eprintln!("A click on a notification was lost: {e}");
                }
                done.call(());
            }
        }
    );

    /// The system's notification centre, or None outside an app bundle (a development build), where asking for it
    /// stops the program.
    fn centre() -> Option<Retained<UNUserNotificationCenter>> {
        let path = NSBundle::mainBundle().bundlePath().to_string();
        path.ends_with(".app").then(UNUserNotificationCenter::currentNotificationCenter)
    }

    pub fn listen(app: &AppHandle) {
        let Some(centre) = centre() else { return };
        let delegate = Delegate::alloc().set_ivars(app.clone());
        let delegate: Retained<Delegate> = unsafe { msg_send![super(delegate), init] };
        centre.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        // The centre doesn't keep its delegate; this one is needed as long as the app runs.
        std::mem::forget(delegate);
    }

    fn failed(error: *mut NSError) -> Option<String> {
        // SAFETY: the system passes an error or null, valid during the call.
        unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string())
    }

    /// The first reminder asks the user to allow notifications; the system remembers the answer.
    pub fn show(_app: &AppHandle, reminder: &Reminder) {
        let Some(centre) = centre() else {
            return eprintln!("No notification for “{}”: this isn’t a packaged app.", reminder.title);
        };
        let reminder = reminder.clone();
        let answered = RcBlock::new(move |allowed: Bool, error: *mut NSError| {
            if allowed.as_bool() {
                deliver(&reminder);
            } else if let Some(reason) = failed(error) {
                eprintln!("Notifications are off: {reason}");
            }
        });
        let options = UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound;
        centre.requestAuthorizationWithOptions_completionHandler(options, &answered);
    }

    fn deliver(reminder: &Reminder) {
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(&reminder.title));
        content.setBody(&NSString::from_str(&reminder.body));
        content.setSound(Some(&UNNotificationSound::defaultSound()));
        let id = NSString::from_str(&reminder.id);
        // No trigger: now.
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&id, &content, None);
        let delivered = RcBlock::new(|error: *mut NSError| {
            if let Some(reason) = failed(error) {
                eprintln!("Could not show a notification: {reason}");
            }
        });
        UNUserNotificationCenter::currentNotificationCenter()
            .addNotificationRequest_withCompletionHandler(&request, Some(&delivered));
    }
}

#[cfg(target_os = "linux")]
mod system {
    use super::{AppHandle, Reminder};
    use notify_rust::Notification;

    /// Each notification waits for its own click.
    pub fn listen(_app: &AppHandle) {}

    /// Notification servers that read the text as markup need `&`, `<` and `>` escaped; others would show the escapes.
    fn body(text: &str) -> String {
        let markup = notify_rust::get_capabilities().is_ok_and(|all| all.iter().any(|c| c == "body-markup"));
        if !markup {
            return text.into();
        }
        text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
    }

    pub fn show(app: &AppHandle, reminder: &Reminder) {
        let (app, reminder) = (app.clone(), reminder.clone());
        // Waiting for the click blocks, until the notification closes.
        std::thread::spawn(move || {
            let shown = Notification::new()
                .appname("Daybird")
                .icon("daybird")
                .summary(&reminder.title)
                .body(&body(&reminder.body))
                .action("default", "Show")
                .show();
            match shown {
                Ok(handle) => handle.wait_for_action(|action| {
                    if action == "default" {
                        crate::notification_clicked(&app, &reminder.id);
                    }
                }),
                Err(e) => eprintln!("Could not show a notification: {e}"),
            }
        });
    }
}

#[cfg(windows)]
mod system {
    use super::{AppHandle, Reminder};
    use tauri_winrt_notification::Toast;

    /// Each notification has its own click handler.
    pub fn listen(_app: &AppHandle) {}

    pub fn show(app: &AppHandle, reminder: &Reminder) {
        // The installer gives the Start menu shortcut this id, which Windows needs to show anything.
        let toast = Toast::new(&app.config().identifier).title(&reminder.title).text1(&reminder.body);
        let (app, id) = (app.clone(), reminder.id.clone());
        let shown = toast
            .on_activated(move |_| {
                crate::notification_clicked(&app, &id);
                Ok(())
            })
            .show();
        if let Err(e) = shown {
            eprintln!("Could not show a notification: {e}");
        }
    }
}
