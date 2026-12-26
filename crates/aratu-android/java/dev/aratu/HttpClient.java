package dev.aratu;

import android.content.Context;

import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/** Sends HTTP requests for native code, and tells it what arrives. */
final class HttpClient {
    private static final Map<Long, HttpTask> TASKS = new ConcurrentHashMap<>();

    private HttpClient() {}

    static void send(Context context, long id, String method, String url, String[] headers,
            byte[] body, int timeoutMillis) {
        HttpRequest request = new HttpRequest(method, url, headers, body, timeoutMillis);
        HttpTask task = new ConnectionTask(context.getApplicationContext(), id, request);
        TASKS.put(id, task);
        task.start();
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

    static native void headArrived(long id, int status, String url, String[] headers);

    static native boolean bodyArrived(long id, byte[] buffer, int count);

    private static native void ended(long id, int error, String message);
}
