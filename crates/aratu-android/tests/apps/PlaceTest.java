package dev.aratu.tests;

import android.Manifest;
import android.content.Context;
import android.location.Criteria;
import android.location.Location;
import android.location.LocationManager;
import android.location.provider.ProviderProperties;
import android.os.Build;
import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;

import java.util.List;

/** Moves the phone of the `services` example, and turns its search for a place off. */
public final class PlaceTest extends ServicesTest {
    private static final List<String> PROVIDERS = List.of(LocationManager.FUSED_PROVIDER,
            LocationManager.GPS_PROVIDER, LocationManager.NETWORK_PROVIDER);
    private static final List<String> PERMISSIONS = List.of(
            Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION);
    private static final String ALLOW =
            "com.android.permissioncontroller:id/permission_allow_foreground_only_button";
    private static final double HARBOR = -27.5954;
    private static final double LIGHTHOUSE = -27.6010;
    private static final double EAST = -48.5480;
    private static final long LEAVING_MILLIS = 1_500;

    private LocationManager manager;

    @Override
    protected void runTests() {
        manager = (LocationManager) getContext().getSystemService(Context.LOCATION_SERVICE);
        shell("appops set dev.aratu.tests android:mock_location allow");
        PROVIDERS.forEach(this::takeOver);
        try {
            openApp();
            allow();
            goTo(HARBOR);
            find();
            follow();
            turnOff();
        } finally {
            PROVIDERS.forEach(manager::removeTestProvider);
            shell("cmd location set-location-enabled true");
            shell("appops set dev.aratu.tests android:mock_location default");
            PERMISSIONS.forEach(name -> shell("pm revoke " + app + " " + name));
        }
    }

    private void takeOver(String provider) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            manager.addTestProvider(provider, new ProviderProperties.Builder()
                    .setAccuracy(ProviderProperties.ACCURACY_FINE).build());
        } else {
            manager.addTestProvider(provider, false, false, false, false, true, true, true,
                    Criteria.POWER_LOW, Criteria.ACCURACY_FINE);
        }
        manager.setTestProviderEnabled(provider, true);
    }

    private void goTo(double latitude) {
        for (String provider : PROVIDERS) {
            Location place = new Location(provider);
            place.setLatitude(latitude);
            place.setLongitude(EAST);
            place.setAccuracy(8);
            place.setTime(System.currentTimeMillis());
            place.setElapsedRealtimeNanos(SystemClock.elapsedRealtimeNanos());
            manager.setTestProviderLocation(provider, place);
        }
    }

    private void allow() {
        open("Use the place");
        waitFor("the question of the system", () ->
                overTheApp(node -> ALLOW.equals(node.getViewIdResourceName())))
                .performAction(AccessibilityNodeInfo.ACTION_CLICK);
        waitFor("what the user said", () ->
                findFirst(node -> textOf(node).equals("Use the place, Allowed")));
        check("the user allows it", true);
    }

    private void find() {
        open("Where am I?");
        waitFor("the place", () -> findText("At -27.5954, -48.5480, to 8 meters"));
        check("the place is told", true);
        check("and is not looked for any more", !isLookedFor());
    }

    private void follow() {
        open("Follow the phone");
        waitFor("where it begins", () -> findText("0 meters away"));
        goTo(LIGHTHOUSE);
        waitFor("where it went", () -> findText("621 meters away"));
        check("the app follows the phone", isLookedFor());
        press(KeyEvent.KEYCODE_HOME);
        SystemClock.sleep(LEAVING_MILLIS);
        check("but not while nobody sees it", !isLookedFor());
        comeBackToApp();
        goTo(HARBOR);
        waitFor("the way back", () -> findText("0 meters away"));
        check("and again when it is back", isLookedFor());
    }

    private void turnOff() {
        shell("cmd location set-location-enabled false");
        waitFor("why it is not known", () -> findText("the phone may not look for its place"));
        check("the user turned it off", true);
        open("Follow the phone");
        SystemClock.sleep(SETTLING_MILLIS);
        check("nobody follows any more", !isLookedFor());
    }

    // After those that ask now come those that did.
    private boolean isLookedFor() {
        return shell("dumpsys location").split("Historical")[0].contains(app);
    }
}
