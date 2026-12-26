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
import java.net.MalformedURLException;
import java.net.URL;
import java.net.URLConnection;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;
import java.util.zip.GZIPInputStream;

/**
 * Sends HTTP requests for native code with {@link HttpURLConnection}, one thread for each. A request
 * that pauses leaves its thread to others until it is resumed.
 */
final class HttpClient {
    private static final int MAX_THREADS = 16;
    private static final int MAX_REDIRECTS = 20;
    private static final long CACHE_BYTES = 64L << 20;
    private static final int BUFFER_BYTES = 16 << 10;

    private static final ThreadPoolExecutor REQUESTS = newPool(MAX_THREADS);
    // Closing a connection can block, and the threads of the requests may all be busy.
    private static final ThreadPoolExecutor DISCONNECTS = newPool(1);
    private static final Map<Long, Task> TASKS = new ConcurrentHashMap<>();

    private HttpClient() {}

    private static ThreadPoolExecutor newPool(int threads) {
        ThreadPoolExecutor pool = new ThreadPoolExecutor(
                threads, threads, 5, TimeUnit.SECONDS, new LinkedBlockingQueue<>(),
                work -> new Thread(work, "aratu-http"));
        pool.allowCoreThreadTimeOut(true);
        return pool;
    }

    static void send(Context context, long id, String method, String url, String[] headers,
            byte[] body, int timeoutMillis) {
        Task task = new Task(context, id, method, url, headers, body, timeoutMillis);
        TASKS.put(id, task);
        REQUESTS.execute(task);
    }

    static void resume(long id) {
        Task task = TASKS.get(id);
        if (task != null) {
            task.resume();
        }
    }

    static void cancel(long id) {
        Task task = TASKS.remove(id);
        if (task != null) {
            task.cancel();
        }
    }

    private static native void headArrived(long id, int status, String url, String[] headers);

    private static native boolean bodyArrived(long id, byte[] buffer, int count);

    private static native void ended(long id, int error, String message);

    private static synchronized void installCache(Context context) {
        if (HttpResponseCache.getInstalled() == null) {
            try {
                HttpResponseCache.install(new File(context.getCacheDir(), "http"), CACHE_BYTES);
            } catch (IOException worksWithoutCache) {}
        }
    }

    private static final class Task implements Runnable {
        private final Context context;
        private final long id;
        private final String[] headers;
        private final int timeoutMillis;
        private String method;
        private String url;
        private byte[] body;
        private volatile HttpURLConnection connection;
        private volatile boolean isCancelled;
        private InputStream incoming;
        private boolean isPaused;

        Task(Context context, long id, String method, String url, String[] headers, byte[] body,
                int timeoutMillis) {
            this.context = context.getApplicationContext();
            this.id = id;
            this.method = method;
            this.url = url;
            this.headers = headers;
            this.body = body;
            this.timeoutMillis = timeoutMillis;
        }

        void cancel() {
            isCancelled = true;
            HttpURLConnection connection = this.connection;
            if (connection != null) {
                DISCONNECTS.execute(connection::disconnect);
            }
        }

        void resume() {
            synchronized (this) {
                if (!isPaused) {
                    return;
                }
                isPaused = false;
            }
            REQUESTS.execute(this);
        }

        @Override
        public void run() {
            try {
                if (incoming == null) {
                    begin();
                }
                if (readUntilPaused()) {
                    incoming.close();
                    end(NetworkErrors.NONE, "");
                }
            } catch (IOException | IllegalArgumentException | SecurityException exception) {
                if (connection != null) {
                    connection.disconnect();
                }
                end(NetworkErrors.codeOf(exception), String.valueOf(exception.getMessage()));
            }
        }

        private void begin() throws IOException {
            installCache(context);
            HttpURLConnection response = request();
            for (int count = 0; count < MAX_REDIRECTS && followRedirect(response); count++) {
                response = request();
            }
            headArrived(id, response.getResponseCode(), url, headersOf(response));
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
            isPaused = bodyArrived(id, buffer, count);
            return isPaused;
        }

        private void end(int error, String message) {
            if (TASKS.remove(id) != null) {
                ended(id, error, message);
            }
        }

        private HttpURLConnection request() throws IOException {
            URL address = new URL(url);
            URLConnection opened = address.openConnection();
            if (!(opened instanceof HttpURLConnection) || address.getHost().isEmpty()) {
                throw new MalformedURLException(url);
            }
            HttpURLConnection request = (HttpURLConnection) opened;
            request.setInstanceFollowRedirects(false);
            request.setConnectTimeout(timeoutMillis);
            request.setReadTimeout(timeoutMillis);
            request.setRequestMethod(method);
            for (int at = 0; at + 1 < headers.length; at += 2) {
                request.addRequestProperty(headers[at], headers[at + 1]);
            }
            if (request.getRequestProperty("Accept-Encoding") == null) {
                request.setRequestProperty("Accept-Encoding", "gzip");
            }
            connection = request;
            if (isCancelled) {
                throw new IOException("cancelled");
            }
            if (body.length > 0) {
                request.setDoOutput(true);
                request.setFixedLengthStreamingMode(body.length);
                try (OutputStream out = request.getOutputStream()) {
                    out.write(body);
                }
            }
            request.getResponseCode();
            return request;
        }

        // `HttpURLConnection` does not follow a redirect from HTTP to HTTPS by itself.
        private boolean followRedirect(HttpURLConnection response) throws IOException {
            int status = response.getResponseCode();
            String location = response.getHeaderField("Location");
            boolean keepsMethod = status == 307 || status == 308;
            boolean isRedirect = keepsMethod || status == 301 || status == 302 || status == 303;
            if (location == null || !isRedirect) {
                return false;
            }
            openBody(response).close();
            url = new URL(response.getURL(), location).toString();
            if (!keepsMethod && !method.equals("HEAD")) {
                method = "GET";
                body = new byte[0];
            }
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
}
