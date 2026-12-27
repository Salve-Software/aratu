package dev.aratu;

import android.Manifest;
import android.content.Context;
import android.content.pm.PackageManager;
import android.os.Build;

import java.io.File;
import java.nio.ByteBuffer;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicBoolean;

/** Sends HTTP requests for native code, and tells it what arrives. */
final class HttpClient {
    private static final Map<Long, HttpTask> TASKS = new ConcurrentHashMap<>();
    private static final AtomicBoolean IS_PREPARED = new AtomicBoolean();
    // The engine ends an app that may not read the state of the network.
    private static volatile Boolean hasEngine;

    private HttpClient() {}

    // The engine takes long to start, and an app that has used it is likely to use it again.
    static void prepare(Context app) {
        if (!IS_PREPARED.getAndSet(true)
                && new File(app.getCacheDir(), EngineTask.STORAGE).isDirectory()) {
            new Thread(() -> {
                if (hasEngine(app)) {
                    EngineTask.engine(app);
                }
            }, "aratu-http").start();
        }
    }

    static void send(Context context, long id, String method, String url, String[] headers,
            long bodyLength, int timeoutMillis, boolean avoidsEngine) {
        Context app = context.getApplicationContext();
        HttpBody body = bodyLength > 0 ? new NativeBody(id, bodyLength) : HttpBody.EMPTY;
        HttpRequest request = new HttpRequest(method, url, headers, body, timeoutMillis);
        HttpTask task = hasEngine(app) && !avoidsEngine
                ? new EngineTask(app, id, request)
                : new ConnectionTask(app, id, request);
        TASKS.put(id, task);
        task.start();
    }

    private static boolean hasEngine(Context app) {
        if (hasEngine == null) {
            hasEngine = Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE
                    && app.checkSelfPermission(Manifest.permission.ACCESS_NETWORK_STATE)
                            == PackageManager.PERMISSION_GRANTED;
        }
        return hasEngine;
    }

    static void resume(long id) {
        HttpTask task = TASKS.get(id);
        if (task != null) {
            task.resume();
        }
    }

    static void cancel(long id) {
        HttpTask task = TASKS.remove(id);
        if (task != null) {
            task.cancel();
        }
    }

    static void end(long id, int error, String message) {
        if (TASKS.remove(id) != null) {
            ended(id, error, message);
        }
    }

    static native int readBody(long id, long offset, ByteBuffer into, int start, int room);

    static native void headArrived(long id, int status, String url, String[] headers);

    static native boolean bodyArrived(long id, byte[] buffer, int count);

    static native int bufferArrived(long id, ByteBuffer buffer, int count);

    private static native void ended(long id, int error, String message);
}
