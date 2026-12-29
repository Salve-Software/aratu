package dev.aratu.push;

import android.content.Context;
import android.content.Intent;
import com.google.firebase.messaging.FirebaseMessaging;
import com.google.firebase.messaging.RemoteMessage;
import dev.aratu.notifications.Notifications;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/** Registers the phone with Firebase, and passes on what comes from there. */
final class Push {
    private static final String LINK = "link";
    private static final String WAKE = "dev.aratu.WAKE";
    // Set once native code has its functions, which are not there in a process that a message started.
    private static volatile boolean isHeard;

    private Push() {}

    static void listen() {
        isHeard = true;
    }

    static void register(Context context) {
        Notifications.createChannel(context);
        try {
            FirebaseMessaging messaging = FirebaseMessaging.getInstance();
            messaging.setAutoInitEnabled(true);
            messaging.register().addOnFailureListener(error -> failed(reasonOf(error)));
        } catch (IllegalStateException isWithoutFirebase) {
            failed(isWithoutFirebase.getMessage());
        }
    }

    private static String reasonOf(Throwable error) {
        Throwable first = error;
        while (first.getCause() != null) {
            first = first.getCause();
        }
        return first.getMessage() == null ? first.toString() : first.getMessage();
    }

    static void tellRegistered(String installation) {
        if (isHeard) {
            registered(installation);
        }
    }

    static void tellReceived(Context context, RemoteMessage message) {
        RemoteMessage.Notification shown = message.getNotification();
        String tag = shown == null ? null : shown.getTag();
        String id = tag == null ? message.getMessageId() : tag;
        String title = shown == null ? null : shown.getTitle();
        String body = shown == null ? null : shown.getBody();
        Map<String, String> data = message.getData();
        List<String> words = new ArrayList<>(List.of(orEmpty(id), orEmpty(title), orEmpty(body)));
        data.forEach((name, value) -> {
            words.add(name);
            words.add(value);
        });
        if (isHeard && received(words.toArray(new String[0]))) {
            return;
        }
        if (shown != null) {
            Notifications.show(context, orEmpty(id), orEmpty(title), orEmpty(body), data.get(LINK));
        } else {
            wake(context, data);
        }
    }

    // Nobody hears this in an app without the feature `refresh`.
    private static void wake(Context context, Map<String, String> data) {
        Intent told = new Intent(WAKE).setPackage(context.getPackageName());
        data.forEach(told::putExtra);
        context.sendBroadcast(told);
    }

    private static String orEmpty(String text) {
        return text == null ? "" : text;
    }

    private static native void registered(String installation);

    private static native void failed(String why);

    private static native boolean received(String[] words);
}
