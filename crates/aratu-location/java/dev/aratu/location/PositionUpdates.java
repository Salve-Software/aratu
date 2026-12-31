package dev.aratu.location;

import android.Manifest;
import android.content.Context;
import android.content.pm.PackageManager;
import android.location.Location;
import android.location.LocationListener;
import android.location.LocationManager;
import android.location.LocationRequest;
import android.location.altitude.AltitudeConverter;
import android.os.Build;

import java.io.IOException;
import java.util.List;
import java.util.concurrent.Future;
import java.util.concurrent.ScheduledThreadPoolExecutor;
import java.util.concurrent.TimeUnit;

/**
 * The positions that the system finds, until it is stopped. A rough one comes from the networks
 * around, or from the satellites where those say nothing. All of it is done on a thread of its own.
 */
final class PositionUpdates implements LocationListener {
    private static final long EXACT_MILLIS = 1_000;
    private static final long ROUGH_MILLIS = 15_000;
    private static final float ROUGH_METERS = 100;
    private static final long PATIENCE_WITH_NETWORKS_MILLIS = 2_000;
    private static final long IDLE_SECONDS = 5;
    private static final ScheduledThreadPoolExecutor THREAD = new ScheduledThreadPoolExecutor(1);

    static {
        THREAD.setKeepAliveTime(IDLE_SECONDS, TimeUnit.SECONDS);
        THREAD.allowCoreThreadTimeOut(true);
        THREAD.setRemoveOnCancelPolicy(true);
    }

    private final Context context;
    private final LocationManager manager;
    private final long number;
    private final boolean isExact;
    private Future<?> satellites;

    private PositionUpdates(Context context, long number, boolean isExact) {
        this.context = context.getApplicationContext();
        this.manager = context.getSystemService(LocationManager.class);
        this.number = number;
        this.isExact = isExact;
    }

    static PositionUpdates start(Context context, long number, boolean isExact) {
        PositionUpdates updates = new PositionUpdates(context, number, isExact);
        THREAD.execute(updates::begin);
        return updates;
    }

    static boolean isTurnedOn(Context context) {
        return context.getSystemService(LocationManager.class).isLocationEnabled();
    }

    void stop() {
        THREAD.execute(this::end);
    }

    private void begin() {
        if (!manager.isLocationEnabled()) {
            turnedOff(number);
        }
        providers(isExact).forEach(this::tellLast);
        ask(isExact);
        if (!isExact) {
            satellites = THREAD.schedule(
                    () -> ask(true), PATIENCE_WITH_NETWORKS_MILLIS, TimeUnit.MILLISECONDS);
        }
    }

    private void end() {
        spareSatellites();
        manager.removeUpdates(this);
    }

    private void spareSatellites() {
        if (satellites != null) {
            satellites.cancel(false);
        }
    }

    // The fused one spares the satellites for an app that may not know the exact place. Before Android
    // 12 such an app may not ask them at all.
    private List<String> providers(boolean withSatellites) {
        boolean canBeExact = context.checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION)
                == PackageManager.PERMISSION_GRANTED;
        boolean isFused = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
                && hasProvider(LocationManager.FUSED_PROVIDER);
        String usual = isFused ? LocationManager.FUSED_PROVIDER : LocationManager.NETWORK_PROVIDER;
        return withSatellites && isFused != canBeExact
                ? List.of(usual, LocationManager.GPS_PROVIDER) : List.of(usual);
    }

    private boolean hasProvider(String name) {
        return manager.getAllProviders().contains(name);
    }

    private void tellLast(String provider) {
        Location last = hasProvider(provider) ? manager.getLastKnownLocation(provider) : null;
        if (last != null) {
            tell(last);
        }
    }

    private void ask(boolean withSatellites) {
        long millis = isExact ? EXACT_MILLIS : ROUGH_MILLIS;
        float meters = isExact ? 0 : ROUGH_METERS;
        for (String provider : providers(withSatellites)) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                LocationRequest request = new LocationRequest.Builder(millis)
                        .setMinUpdateDistanceMeters(meters)
                        .setQuality(withSatellites
                                ? LocationRequest.QUALITY_HIGH_ACCURACY
                                : LocationRequest.QUALITY_BALANCED_POWER_ACCURACY)
                        .build();
                manager.requestLocationUpdates(provider, request, THREAD, this);
            } else if (hasProvider(provider)) {
                manager.requestLocationUpdates(provider, millis, meters, THREAD, this);
            }
        }
    }

    @Override
    public void onLocationChanged(Location location) {
        spareSatellites();
        tell(location);
    }

    private void tell(Location location) {
        moved(number, location.getLatitude(), location.getLongitude(),
                location.hasAccuracy() ? location.getAccuracy() : Double.NaN,
                altitudeOf(location),
                location.hasSpeed() ? location.getSpeed() : Double.NaN,
                location.hasBearing() ? location.getBearing() : Double.NaN,
                location.getTime());
    }

    // What a satellite tells is not from the sea on, but from an even earth.
    private double altitudeOf(Location location) {
        if (!location.hasAltitude()) {
            return Double.NaN;
        }
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            return location.getAltitude();
        }
        try {
            if (!location.hasMslAltitude()) {
                new AltitudeConverter().addMslAltitudeToLocation(context, location);
            }
            return location.getMslAltitudeMeters();
        } catch (IOException | IllegalArgumentException unknown) {
            return location.getAltitude();
        }
    }

    @Override
    public void onProviderDisabled(String provider) {
        if (!manager.isLocationEnabled()) {
            turnedOff(number);
        }
    }

    private static native void moved(long number, double latitude, double longitude,
            double accuracy, double altitude, double speed, double course, long time);

    private static native void turnedOff(long number);
}
