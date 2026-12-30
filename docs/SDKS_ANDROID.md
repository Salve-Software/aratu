# SDKs and Java on Android

An app of Aratu has no project of Gradle. What others made for Android, and what only Java can be, is
named in its `Cargo.toml`. `aratu run` and `aratu build` bring it, with all that it needs, and put it in
the app:

```toml
[package.metadata.aratu.android]
sdks = ["com.google.firebase:firebase-messaging:26.0.3", "com.onesignal:OneSignal:5.11.2"]
google-services = "google-services.json"
java = "android"
```

The paths begin at the folder of the package. A crate that wraps an SDK can have the same table in a
`Cargo.toml` of its own, and gives the SDK to each app that depends on it. It needs what every app for
Android does, and `curl`.

## 1. An SDK

An entry of `sdks` is what its maker writes in `implementation("…")`, with the version, or the path of an
`.aar` or a `.jar`.

- What it needs is looked for in the repository of Google and in Maven Central, by the rules of Gradle: of
  each library the latest version that anything asks for. `repositories = ["https://maven.example.com"]`
  names others to ask.
- A list of versions, which Gradle calls a platform, is an entry too. After
  `com.google.firebase:firebase-bom:35.3.0`, what it lists needs no version:
  `com.google.firebase:firebase-messaging`.
- What was found is written to `aratu.lock`, beside the `Cargo.toml`, with a sum of each file. Keep it with
  the code, and each build has the same. The tool looks again when `sdks` changes, or without the file.

A release has only the code that is used, as the tool of Google finds it (R8). An SDK brings the rules for
that. The app needs some of its own only for what it finds by its name, in the file that `rules` names. Its
own Java stays as it is.

## 2. Java of your own

`java` names a folder with `.java` files, which can use the SDKs. A class with a `static` method is the
easiest door:

```java
package com.example.boats;

import android.content.Context;
import com.onesignal.OneSignal;
import java.util.function.Consumer;

final class Push {
    static void start(Context context, Consumer<String> told) {
        OneSignal.initWithContext(context, "00000000-0000-0000-0000-000000000000");
        told.accept(OneSignal.getSdkVersion());
    }
}
```

Rust calls it by the crate `jni`, with `jni = "0.22"` under
`[target.'cfg(target_os = "android")'.dependencies]`:

```rust
use aratu::{android, reply};
use jni::objects::{JString, JValue};
use jni::{jni_sig, jni_str};

pub async fn start() -> Option<String> {
    let (sender, version) = reply();
    android::run_on_main_thread(|env, activity| {
        let told = android::callback(env, |env, version| {
            sender.send(env.as_cast::<JString>(version)?.try_to_string(env)?);
            Ok(())
        })?;
        let class = env.find_class(jni_str!("com/example/boats/Push"))?;
        let signature = jni_sig!("(Landroid/content/Context;Ljava/util/function/Consumer;)V");
        let arguments = [JValue::Object(activity), JValue::Object(&told)];
        env.call_static_method(class, jni_str!("start"), signature, &arguments)?;
        Ok(())
    });
    version.await
}
```

It goes in a module with `#[cfg(target_os = "android")]`, as the desktop and the tests have no Java. What
an SDK shows on the screen is an activity of its own, or a view for `native`. `aratu docs android` has the
rest of `aratu::android`.

## 3. Firebase

`google-services` is the file that the console of Firebase gives. The SDKs find what is in it as the app
starts, also when a message starts it and nobody opens it. The app has to be one of those in the file, by
its `identifier`.

Crashlytics wants the number of a build, too. `firebase crashlytics:mappingfile:generateid` writes it to a
file that goes in the folder `resources`.

## 4. The manifest

The permissions, the services and the rest that the manifest of an SDK asks for go into that of the app.

- `without` leaves out what has one of these names, wherever an SDK has it:

  ```toml
  without = ["com.google.android.gms.permission.AD_ID", "androidx.work.WorkManagerInitializer"]
  ```

- An SDK that asks for a word, such as `appAuthRedirectScheme`, gets it from a table:

  ```toml
  [package.metadata.aratu.android.placeholders]
  appAuthRedirectScheme = "com.example.boats"
  ```

- `application` names a file with elements that go in `<application>`, such as the key of a map:

  ```xml
  <meta-data android:name="com.google.android.geo.API_KEY" android:value="AIza…" />
  ```

## 5. An activity of your own

Some SDKs only take a `ComponentActivity`, a class of AndroidX. Make one with an `AratuDelegate`, as in
`aratu docs existing-app`, and name it:

```toml
activity = "com.example.boats.BoatsActivity"
```

## 6. What it does to the start

What an SDK starts by itself runs before the first screen, on the main thread. Its manifest has a
`<provider>` for that. `without` leaves it out, and your Java starts the SDK later, as its maker tells:
after `settled().await`, no screen waits for it.
