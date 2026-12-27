package dev.aratu;

import android.annotation.TargetApi;
import android.content.Context;
import android.net.http.HttpEngine;
import android.net.http.HttpException;
import android.net.http.NetworkException;
import android.net.http.UploadDataProvider;
import android.net.http.UploadDataSink;
import android.net.http.UrlRequest;
import android.net.http.UrlResponseInfo;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;

import java.io.File;
import java.io.IOException;
import java.net.MalformedURLException;
import java.nio.ByteBuffer;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.Executor;
import java.util.concurrent.ThreadPoolExecutor;

/** A request with the {@link HttpEngine} of the system, which calls it on a thread of its own. */
@TargetApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
final class EngineTask implements HttpTask, Runnable, UrlRequest.Callback {
    static final String STORAGE = "http-engine";
    private static final long CACHE_BYTES = 64L << 20;
    private static final int FIRST_BUFFER = 16 << 10;
    private static final int LARGEST_BUFFER = 256 << 10;
    private static final String FORM = "application/x-www-form-urlencoded";

    private static final ThreadPoolExecutor STARTS = ConnectionTask.newPool(1);
    // Reading a file takes the disk, which the thread of the network must not wait for.
    private static final ThreadPoolExecutor READS = ConnectionTask.newPool(1);
    private static final Executor AT_ONCE = Runnable::run;
    private static final Handler TIMER = new Handler(Looper.getMainLooper());
    // The cache lets one request for a URL wait until another has its response.
    private static final Set<String> CACHED_URLS = ConcurrentHashMap.newKeySet();
    private static HttpEngine engine;

    private final Context context;
    private final long id;
    private final Runnable watch = this::endIfSilent;
    private HttpRequest request;
    private UrlRequest running;
    private ByteBuffer buffer;
    private String cachedUrl;
    private int redirects;
    private volatile boolean isCancelled;
    private boolean isPaused;
    private volatile long lastHeard;

    EngineTask(Context context, long id, HttpRequest request) {
        this.context = context;
        this.id = id;
        this.request = request;
    }

    static synchronized HttpEngine engine(Context context) {
        if (engine == null) {
            File storage = new File(context.getCacheDir(), STORAGE);
            boolean hasStorage = storage.isDirectory() || storage.mkdirs();
            HttpEngine.Builder builder = new HttpEngine.Builder(context)
                    .setEnableBrotli(true)
                    .setUserAgent(System.getProperty("http.agent"));
            if (hasStorage) {
                builder.setStoragePath(storage.getPath())
                        .setEnableHttpCache(HttpEngine.Builder.HTTP_CACHE_DISK, CACHE_BYTES);
            }
            engine = builder.build();
        }
        return engine;
    }

    @Override
    public void start() {
        STARTS.execute(this);
    }

    @Override
    public void run() {
        try {
            begin();
        } catch (MalformedURLException | IllegalArgumentException exception) {
            end(NetworkErrors.codeOf(exception), String.valueOf(exception.getMessage()));
        }
    }

    private void begin() throws MalformedURLException {
        request.address();
        HttpEngine engine = engine(context);
        synchronized (this) {
            if (isCancelled) {
                return;
            }
            running = build(engine);
            heard();
            TIMER.postDelayed(watch, request.timeoutMillis);
            running.start();
        }
    }

    private UrlRequest build(HttpEngine engine) {
        cachedUrl = CACHED_URLS.add(request.url) ? request.url : null;
        UrlRequest.Builder builder = engine.newUrlRequestBuilder(request.url, AT_ONCE, this)
                .setCacheDisabled(cachedUrl == null)
                .setDirectExecutorAllowed(true)
                .setHttpMethod(request.method);
        for (int at = 0; at + 1 < request.headers.length; at += 2) {
            builder.addHeader(request.headers[at], request.headers[at + 1]);
        }
        if (request.body.length() > 0) {
            if (!request.hasHeader("Content-Type")) {
                builder.addHeader("Content-Type", FORM);
            }
            boolean isShort = request.body.length() <= FIRST_BUFFER;
            builder.setUploadDataProvider(new Upload(request.body), isShort ? AT_ONCE : READS);
        }
        return builder.build();
    }

    private void heard() {
        lastHeard = SystemClock.uptimeMillis();
    }

    private void endIfSilent() {
        long silence = SystemClock.uptimeMillis() - lastHeard;
        if (silence < request.timeoutMillis || isPaused()) {
            TIMER.postDelayed(watch, Math.max(request.timeoutMillis - silence, 1_000));
            return;
        }
        HttpClient.end(id, NetworkErrors.TIMED_OUT, "");
        cancel();
    }

    private synchronized boolean isPaused() {
        return isPaused;
    }

    private void end(int error, String message) {
        leave();
        HttpClient.end(id, error, message);
    }

    private synchronized void leave() {
        TIMER.removeCallbacks(watch);
        if (cachedUrl != null) {
            CACHED_URLS.remove(cachedUrl);
            cachedUrl = null;
        }
    }

    @Override
    public synchronized void resume() {
        if (isPaused) {
            isPaused = false;
            heard();
            read(running, LARGEST_BUFFER);
        }
    }

    // The network may be telling of a part of the body, and the interface does not wait for it.
    @Override
    public void cancel() {
        isCancelled = true;
        STARTS.execute(this::stop);
    }

    private synchronized void stop() {
        leave();
        if (running != null) {
            running.cancel();
        }
    }

    private void read(UrlRequest from, int room) {
        buffer.clear();
        buffer.limit(Math.min(room, buffer.capacity()));
        from.read(buffer);
    }

    @Override
    public void onRedirectReceived(UrlRequest from, UrlResponseInfo response, String location)
            throws MalformedURLException {
        heard();
        if (redirects++ == HttpRequest.MAX_REDIRECTS) {
            from.cancel();
            end(NetworkErrors.OTHER, "too many redirects");
            return;
        }
        boolean startsAnew = request.takesCredentialsAway(location);
        request = request.redirected(response.getHttpStatusCode(), location);
        if (startsAnew) {
            from.cancel();
            leave();
            start();
        } else {
            from.followRedirect();
        }
    }

    @Override
    public void onResponseStarted(UrlRequest from, UrlResponseInfo response) {
        heard();
        String[] headers = headersOf(response);
        HttpClient.headArrived(id, response.getHttpStatusCode(), response.getUrl(), headers);
        buffer = ByteBuffer.allocateDirect(FIRST_BUFFER);
        read(from, FIRST_BUFFER);
    }

    @Override
    public void onReadCompleted(UrlRequest from, UrlResponseInfo response, ByteBuffer filled) {
        heard();
        synchronized (this) {
            int room = HttpClient.bufferArrived(id, filled, filled.position());
            isPaused = room == 0;
            boolean isWhole = filled.position() == filled.capacity();
            if (isWhole && filled.capacity() < LARGEST_BUFFER) {
                buffer = ByteBuffer.allocateDirect(4 * filled.capacity());
            }
            if (!isPaused) {
                read(from, room);
            }
        }
    }

    @Override
    public void onSucceeded(UrlRequest from, UrlResponseInfo response) {
        end(NetworkErrors.NONE, "");
    }

    @Override
    public void onFailed(UrlRequest from, UrlResponseInfo response, HttpException exception) {
        end(codeOf(exception), String.valueOf(exception.getMessage()));
    }

    private static int codeOf(HttpException exception) {
        String message = String.valueOf(exception.getMessage());
        if (message.contains("ERR_CERT_") || message.contains("ERR_SSL_")
                || message.contains("ERR_CLEARTEXT_NOT_PERMITTED")) {
            return NetworkErrors.UNTRUSTED;
        } else if (!(exception instanceof NetworkException)) {
            return NetworkErrors.OTHER;
        }
        switch (((NetworkException) exception).getErrorCode()) {
            case NetworkException.ERROR_HOSTNAME_NOT_RESOLVED:
            case NetworkException.ERROR_INTERNET_DISCONNECTED:
            case NetworkException.ERROR_CONNECTION_REFUSED:
            case NetworkException.ERROR_ADDRESS_UNREACHABLE:
                return NetworkErrors.UNREACHABLE;
            case NetworkException.ERROR_TIMED_OUT:
            case NetworkException.ERROR_CONNECTION_TIMED_OUT:
                return NetworkErrors.TIMED_OUT;
            default:
                return NetworkErrors.OTHER;
        }
    }

    @Override
    public void onCanceled(UrlRequest from, UrlResponseInfo response) {}

    private static String[] headersOf(UrlResponseInfo response) {
        List<String> pairs = new ArrayList<>();
        Map<String, List<String>> headers = response.getHeaders().getAsMap();
        for (Map.Entry<String, List<String>> header : headers.entrySet()) {
            pairs.add(header.getKey());
            pairs.add(String.join(", ", header.getValue()));
        }
        return pairs.toArray(new String[0]);
    }

    private final class Upload extends UploadDataProvider {
        private final HttpBody body;
        private long offset;

        Upload(HttpBody body) {
            this.body = body;
        }

        @Override
        public long getLength() {
            return body.length();
        }

        @Override
        public void read(UploadDataSink sink, ByteBuffer into) throws IOException {
            heard();
            offset += body.read(offset, into);
            sink.onReadSucceeded(false);
        }

        @Override
        public void rewind(UploadDataSink sink) {
            offset = 0;
            sink.onRewindSucceeded();
        }
    }
}
