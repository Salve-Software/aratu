//! What the user set for all apps. macOS has no bold text among it.

use objc2::sel;
use objc2_app_kit::{NSWorkspace, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification};

use super::AratuView;
use crate::host::Preferences;

pub(super) fn preferences() -> Preferences {
    let workspace = NSWorkspace::sharedWorkspace();
    Preferences {
        reduced_motion: workspace.accessibilityDisplayShouldReduceMotion(),
        bold_text: false,
        more_contrast: workspace.accessibilityDisplayShouldIncreaseContrast(),
        reduced_transparency: workspace.accessibilityDisplayShouldReduceTransparency(),
    }
}

pub(super) fn observe_preferences(view: &AratuView) {
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: the view has the method, which takes the notification, and the center does not keep it.
    unsafe {
        center.addObserver_selector_name_object(
            view,
            sel!(preferencesChanged:),
            Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
            None,
        );
    }
}
