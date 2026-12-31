# SDKs and extensions on iOS

An app of Aratu has no project of Xcode. What others made for iPhones, and what only Swift can be, is
named in its `Cargo.toml`. `aratu run` and `aratu build` put it in the app and sign it, in the order
that the system asks for. Those for Android are another topic, `aratu docs sdks-android`.

```toml
[package.metadata.aratu.ios]
frameworks = ["vendor/OneSignal", "vendor/Intercom.xcframework", "vendor/Firebase", "ios/Boats"]
extensions = ["ios/PushService"]
files = ["vendor/GoogleService-Info.plist"]
entitlements = "ios/App.entitlements"
```

The paths begin at the folder of the package. A crate that wraps an SDK can have the same table in a
`Cargo.toml` of its own, and gives the SDK to each app that depends on it. It needs Xcode, and nothing
of CocoaPods or of the Swift Package Manager.

## 1. An SDK

An entry of `frameworks` is an `.xcframework`, or a folder with several of them at any depth: the
download of an SDK, as it was unpacked. The tool takes what is for the system that it builds for.

- A dynamic framework goes in the app as it is, without its headers.
- Static libraries, which Firebase is made of, become one framework with the name of the folder. All
  the parts of such an SDK go in one folder, and one that needs another SDK comes after it.
- What they need of the system is found by the tool. There is no list of it to write.

Keep each `.xcframework` whole, also what it has for other systems. The signature of its maker is for
all of it, and the App Store asks for it of
[the SDKs that many apps have](https://developer.apple.com/support/third-party-SDK-requirements/).
`aratu build ios --store` tells which ones were changed.

The app is not linked to them. If it were, the system would load each one, with all that it needs,
before the first line of the app. The app asks for them instead:

```rust
use aratu::system::load_framework;

spawn(async {
    match load_framework("OneSignalFramework").await {
        Ok(()) => push::start(),
        Err(reason) => eprintln!("no push: {reason}"),
    }
});
```

Wherever it is called, it begins on another thread once the app has been open for two seconds and
stands still, so no screen waits for it. While somebody writes in a field it does not. The name is that of
the framework that the app calls, and those that it needs come with it. Until then its classes do not
exist: `class!` ends the app, and what is meant for the SDK, such as who signed in, has to wait. In a test
and on Android it is an error, and the app goes on without it.

Several are loaded one at a time, in the order in which the app asked for them, also from different parts of
it. Each is started before the next one is loaded, as a start would wait for that, and the screen with it.
Ask first for the one that reports crashes. What breaks the app before that comes to `on_crash`, at the next start:
`aratu docs system`.

### What the user asks for before that

A tap on "Chat" cannot wait until the app is at rest. `load_framework_now` loads at once:

```rust
use aratu::system::{load_framework, load_framework_now};

spawn(async {
    if load_framework("ChatKit").await.is_ok() {
        chat::set_up();
    }
});

let is_opening = signal(false);
button("Chat with us").busy(is_opening).on_tap(move || {
    spawn(async move {
        is_opening.set(true);
        if load_framework_now("ChatKit").await.is_ok() {
            chat::open();
        }
        is_opening.set(false);
    })
})
```

Who waits for the same framework with `load_framework` has it then too, and goes on first: `set_up` runs
before `open`. If it is there already, `load_framework_now` ends at once. Other frameworks still wait for
the app to be at rest.

An SDK can take a second to load, which is what `busy` is for. In the first two seconds after the app was
opened the screen may stand still meanwhile: what iOS itself does then waits for the library too.

Most SDKs can be called from Objective-C, and so from Rust, with the crates `objc2` and
`objc2-foundation` under `[target.'cfg(target_os = "ios")'.dependencies]`:

```rust
use objc2::{class, msg_send};
use objc2_foundation::{NSDictionary, ns_string};

pub fn start() {
    let options: Option<&NSDictionary> = None;
    let id = ns_string!("00000000-0000-0000-0000-000000000000");
    // SAFETY: this is the signature in the header of the SDK, and the main thread.
    unsafe {
        let () = msg_send![class!(OneSignal), initialize: id, withLaunchOptions: options];
    }
}
```

## 2. Swift of your own

Some can only be called from Swift. For those an entry of `frameworks` is a folder with `.swift` or
`.m` files. It becomes a framework with the name of the folder, and may import all the others. A class
with `@objc` is its door:

```swift
import WidgetKit

@objc(Boats) public class Boats: NSObject {
    @objc public static func refresh() {
        WidgetCenter.shared.reloadAllTimelines()
    }
}
```

After `load_framework("Boats").await`, `msg_send![class!(Boats), refresh]` calls it.

## 3. Extensions

A widget of the home screen needs no Swift: `aratu docs widgets`. One that SwiftUI itself draws, and what else
runs beside an app, is an extension.

An entry of `extensions` is a folder with `.swift` or `.m` files and an `Info.plist`, as a target of
Xcode has them. Catalogs, pictures and sounds in it go along. The `Info.plist` only has to say of what
kind it is:

```xml
<plist version="1.0"><dict>
    <key>NSExtension</key><dict>
        <key>NSExtensionPointIdentifier</key><string>com.apple.usernotifications.service</string>
        <key>NSExtensionPrincipalClass</key><string>$(PRODUCT_MODULE_NAME).PushService</string>
    </dict>
</dict></plist>
```

- Its name is that of the folder, and its identifier that of the app, a dot and the name. Its version
  is that of the app.
- What Xcode writes as `$(PRODUCT_MODULE_NAME)` is understood.
- One that needs more than iOS 16 says so with `MinimumOSVersion`.
- It may import the SDKs, as the service that changes a notification before it is shown does.
- It is a program apart, in another process. It has the files of the app only in a group that both name
  in their entitlements.

Storyboards and App Intents are not built.

## 4. What it is entitled to

`entitlements` names the file of the app, and an extension has its own beside its sources. On a
simulator they are given as they are asked for:

```xml
<plist version="1.0"><dict>
    <key>aps-environment</key><string>development</string>
    <key>com.apple.security.application-groups</key>
    <array><string>group.com.example.boats</string></array>
</dict></plist>
```

On phones the provisioning profile has to allow each of them, and the tool names one that it does not.
`aps-environment` is as the profile has it. An extension has an identifier of its own, so it needs a
profile of its own too:

```sh
export ARATU_PROVISIONING_PROFILE=$PWD/boats.mobileprovision:$PWD/boats-push.mobileprovision
```

## 5. Files

`files` go beside the program, where an SDK looks for what it is told, as Firebase does for
`GoogleService-Info.plist`. A folder goes there with all that is in it. Your own app has its files
from `include_bytes!`, on every system.
