package dev.aratu;

import android.os.Handler;
import android.os.Looper;

import java.util.concurrent.CompletableFuture;

/** The thread of an app, or of all that are open if the library has them together. */
final class AppThread {
    private static final long STACK_BYTES = 2 << 20;
    private static CompletableFuture<Handler> shared;

    private AppThread() {}

    static void run(Native app) {
        if (Native.shareAThread()) {
            runWithOthers(app);
        } else {
            start(() -> {
                Looper.prepare();
                app.run();
            });
        }
    }

    private static synchronized void runWithOthers(Native app) {
        if (shared == null) {
            shared = new CompletableFuture<>();
            start(() -> {
                Looper.prepare();
                shared.complete(new Handler(Looper.myLooper()));
                Looper.loop();
            });
        }
        shared.thenAccept(handler -> handler.post(app::run));
    }

    private static void start(Runnable work) {
        new Thread(null, work, "aratu-app", STACK_BYTES).start();
    }
}
