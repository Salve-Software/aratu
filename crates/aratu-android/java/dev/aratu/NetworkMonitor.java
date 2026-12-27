package dev.aratu;

import android.content.Context;
import android.net.ConnectivityManager;
import android.net.Network;
import android.util.Log;

/** Tells native code whether the app has a network, each time that this changes. */
final class NetworkMonitor extends ConnectivityManager.NetworkCallback {
    private NetworkMonitor() {}

    // The system tells of a network that is there, and says nothing where there is none.
    static void start(Context context) {
        ConnectivityManager networks =
                context.getApplicationContext().getSystemService(ConnectivityManager.class);
        try {
            if (networks.getActiveNetwork() == null) {
                changed(false);
            }
            networks.registerDefaultNetworkCallback(new NetworkMonitor());
        } catch (SecurityException notAllowed) {
            Log.w("Aratu", "nobody tells whether there is a network", notAllowed);
        }
    }

    // It follows `onAvailable` for each network, so that is not needed.
    @Override
    public void onBlockedStatusChanged(Network network, boolean isBlocked) {
        changed(!isBlocked);
    }

    @Override
    public void onLost(Network network) {
        changed(false);
    }

    private static native void changed(boolean isOnline);
}
