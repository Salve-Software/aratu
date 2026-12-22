//! The menu bar every app has: what hides it, ends it and puts its window away, with their keys.

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::{NSString, ns_string};

/// The bar of an app of this name.
pub(super) fn bar(name: &str, mtm: MainThreadMarker) -> Retained<NSMenu> {
    let bar = NSMenu::new(mtm);
    let app = add_menu(&bar, name);
    add(
        &app,
        &format!("About {name}"),
        sel!(orderFrontStandardAboutPanel:),
        "",
    );
    app.addItem(&NSMenuItem::separatorItem(mtm));
    add(&app, &format!("Hide {name}"), sel!(hide:), "h");
    let others = add(&app, "Hide Others", sel!(hideOtherApplications:), "h");
    others
        .setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Option);
    add(&app, "Show All", sel!(unhideAllApplications:), "");
    app.addItem(&NSMenuItem::separatorItem(mtm));
    add(&app, &format!("Quit {name}"), sel!(terminate:), "q");

    let window = add_menu(&bar, "Window");
    add(&window, "Close", sel!(performClose:), "w");
    add(&window, "Minimize", sel!(performMiniaturize:), "m");
    add(&window, "Zoom", sel!(performZoom:), "");
    bar
}

fn add_menu(bar: &NSMenu, title: &str) -> Retained<NSMenu> {
    let mtm = bar.mtm();
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
    let item = NSMenuItem::new(mtm);
    item.setSubmenu(Some(&menu));
    bar.addItem(&item);
    menu
}

/// Adds what sends `action` to whoever takes it, with the command key and `key`, if there is one.
fn add(menu: &NSMenu, title: &str, action: Sel, key: &str) -> Retained<NSMenuItem> {
    let key = match key {
        "" => ns_string!("").into(),
        key => NSString::from_str(key),
    };
    // SAFETY: AppKit's own actions, each of which takes the item as its sender.
    unsafe {
        menu.addItemWithTitle_action_keyEquivalent(&NSString::from_str(title), Some(action), &key)
    }
}
