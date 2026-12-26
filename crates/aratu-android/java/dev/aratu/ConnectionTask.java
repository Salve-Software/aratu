package dev.aratu;

import android.content.Context;
import android.net.http.HttpResponseCache;

import java.io.ByteArrayInputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.PushbackInputStream;
import java.net.HttpURLConnection;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;
import java.util.zip.GZIPInputStream;

/**
 * A request with {@link HttpURLConnection}, on a thread for each. One that pauses leaves its thread
 * to others until it is resumed.
 */
final class ConnectionTask implements HttpTask, Runnable {
    private static final int MAX_THREADS = 16;
    private static final long CACHE_BYTES = 64L << 20;
    private static final int BUFFER_BYTES = 16 << 10;

    private static final ThreadPoolExecutor REQUESTS = newPool(MAX_THREADS);
    // Closing a connection can block, and the threads of the requests may all be busy.
    private static final ThreadPoolExecutor DISCONNECTS = newPool(1);

    private final Context context;
    private final long id;
    private HttpRequest request;
    private volatile HttpURLConnection connection;
    private volatile boolean isCancelled;
    private InputStream incoming;
    private boolean isPaused;

    ConnectionTask(Context context, long id, HttpRequest request) {
        this.context = context;
        this.id = id;
        this.request = request;
    }

    private static ThreadPoolExecutor newPool(int threads) {
        ThreadPoolExecutor pool = new ThreadPoolExecutor(
                threads, threads, 5, TimeUnit.SECONDS, new LinkedBlockingQueue<>(),
                work -> new Thread(work, "aratu-http"));
        pool.allowCoreThreadTimeOut(true);
        return pool;
    }

    private static synchronized void installCache(Context context) {
        if (HttpResponseCache.getInstalled() == null) {
            try {
                HttpResponseCache.install(new File(context.getCacheDir(), "http"), CACHE_BYTES);
            } catch (IOException worksWithoutCache) {}
        }
    }

    @Override
    public void start() {
        REQUESTS.execute(this);
    }

    @Override
    public void resume() {
        synchronized (this) {
            if (!isPaused) {
                return;
            }
            isPaused = false;
        }
        REQUESTS.execute(this);
    }

    @Override
    public void cancel() {
        isCancelled = true;
        HttpURLConnection connection = this.connection;
        if (connection != null) {
            DISCONNECTS.execute(connection::disconnect);
        }
    }

    @Override
    public void run() {
        try {
            if (incoming == null) {
                begin();
            }
            if (readUntilPaused()) {
                incoming.close();
                HttpClient.end(id, NetworkErrors.NONE, "");
            }
        } catch (IOException | IllegalArgumentException | SecurityException exception) {
            if (connection != null) {
                connection.disconnect();
            }
            String message = String.valueOf(exception.getMessage());
            HttpClient.end(id, NetworkErrors.codeOf(exception), message);
        }
    }

    private void begin() throws IOException {
        installCache(context);
        HttpURLConnection response = connect();
        for (int count = 0; followRedirect(response); count++) {
            if (count == HttpRequest.MAX_REDIRECTS) {
                throw new IOException("too many redirects");
            }
            response = connect();
        }
        int status = response.getResponseCode();
        HttpClient.headArrived(id, status, request.url, headersOf(response));
        incoming = openBody(response);
    }

    private boolean readUntilPaused() throws IOException {
        byte[] buffer = new byte[BUFFER_BYTES];
        for (int count = incoming.read(buffer); count >= 0; count = incoming.read(buffer)) {
            if (handOver(buffer, count)) {
                return false;
            }
        }
        return true;
    }

    private synchronized boolean handOver(byte[] buffer, int count) {
        isPaused = HttpClient.bodyArrived(id, buffer, count);
        return isPaused;
    }

    private HttpURLConnection connect() throws IOException {
        HttpURLConnection opened = (HttpURLConnection) request.address().openConnection();
        opened.setInstanceFollowRedirects(false);
        opened.setConnectTimeout(request.timeoutMillis);
        opened.setReadTimeout(request.timeoutMillis);
        opened.setRequestMethod(request.method);
        for (int at = 0; at + 1 < request.headers.length; at += 2) {
            opened.addRequestProperty(request.headers[at], request.headers[at + 1]);
        }
        if (opened.getRequestProperty("Accept-Encoding") == null) {
            opened.setRequestProperty("Accept-Encoding", "gzip");
        }
        connection = opened;
        if (isCancelled) {
            throw new IOException("cancelled");
        }
        if (request.body.length > 0) {
            opened.setDoOutput(true);
            opened.setFixedLengthStreamingMode(request.body.length);
            try (OutputStream out = opened.getOutputStream()) {
                out.write(request.body);
            }
        }
        opened.getResponseCode();
        return opened;
    }

    // `HttpURLConnection` does not follow a redirect from HTTP to HTTPS by itself.
    private boolean followRedirect(HttpURLConnection response) throws IOException {
        int status = response.getResponseCode();
        String location = response.getHeaderField("Location");
        if (location == null || !HttpRequest.isRedirect(status)) {
            return false;
        }
        openBody(response).close();
        request = request.redirected(status, location);
        return true;
    }

    private static boolean hasLengthButNoBody(HttpURLConnection response) throws IOException {
        return response.getResponseCode() == HttpURLConnection.HTTP_NOT_MODIFIED
                && response.getContentLengthLong() > 0;
    }

    private static InputStream openBody(HttpURLConnection response) throws IOException {
        if (hasLengthButNoBody(response)) {
            response.disconnect();
            return new ByteArrayInputStream(new byte[0]);
        }
        InputStream body = response.getResponseCode() >= 400
                ? response.getErrorStream()
                : response.getInputStream();
        if (body == null) {
            return new ByteArrayInputStream(new byte[0]);
        }
        return isWholeGzip(response) ? unpack(body) : body;
    }

    private static boolean isWholeGzip(HttpURLConnection response) throws IOException {
        return "gzip".equalsIgnoreCase(response.getContentEncoding())
                && response.getResponseCode() != HttpURLConnection.HTTP_PARTIAL;
    }

    private static InputStream unpack(InputStream packed) throws IOException {
        PushbackInputStream body = new PushbackInputStream(packed);
        int first = body.read();
        if (first < 0) {
            return body;
        }
        body.unread(first);
        return new GZIPInputStream(body, BUFFER_BYTES);
    }

    private static String[] headersOf(HttpURLConnection response) {
        List<String> pairs = new ArrayList<>();
        for (Map.Entry<String, List<String>> header : response.getHeaderFields().entrySet()) {
            if (header.getKey() != null) {
                pairs.add(header.getKey());
                pairs.add(String.join(", ", header.getValue()));
            }
        }
        return pairs.toArray(new String[0]);
    }
}
