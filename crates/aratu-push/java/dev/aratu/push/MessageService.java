package dev.aratu.push;

import com.google.firebase.messaging.FirebaseMessagingService;
import com.google.firebase.messaging.RemoteMessage;

/** Hears from Firebase, also before the app has asked for anything. */
public final class MessageService extends FirebaseMessagingService {
    @Override
    public void onRegistered(String installation) {
        Push.tellRegistered(installation);
    }

    @Override
    public void onMessageReceived(RemoteMessage message) {
        Push.tellReceived(this, message);
    }
}
