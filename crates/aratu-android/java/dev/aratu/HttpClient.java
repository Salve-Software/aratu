package dev.aratu;

import android.content.Context;
import android.net.http.HttpResponseCache;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.ConnectException;
import java.net.HttpURLConnection;
import java.net.MalformedURLException;
import java.net.NoRouteToHostException;
import java.net.SocketTimeoutException;
import java.net.URL;
import java.net.URLConnection;
import java.net.UnknownHostException;
import java.net.UnknownServiceException;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;
import javax.net.ssl.SSLException;

/** Sends HTTP requests for native code with {@link HttpURLConnection}, one thread for each. */
final class HttpClient {
    private static final int MAX_THREADS = 16;
    private static final int MAX_REDIRECTS = 20;
    private static final long CACHE_BYTES = 64L << 20;

    private static final int INVALID_URL = 1;
    private static final int UNREACHABLE = 2;
    private static final int TIMED_OUT = 3;
    private static final int UNTRUSTED = 4;
    private static final int OTHER = 5;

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

    static void cancel(long id) {
        Task task = TASKS.remove(id);
        if (task != null) {
            task.cancel();
        }
    }

    private static native void succeeded(long id, int status, String[] headers, byte[] body);

    private static native void failed(long id, int error, String message);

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

        @Override
        public void run() {
            try {
                installCache(context);
                HttpURLConnection response = request();
                for (int count = 0; count < MAX_REDIRECTS && followRedirect(response); count++) {
                    response = request();
                }
                byte[] content = readBody(response);
                int status = response.getResponseCode();
                if (TASKS.remove(id) != null) {
                    succeeded(id, status, headersOf(response), content);
                }
            } catch (IOException | IllegalArgumentException | SecurityException exception) {
                if (TASKS.remove(id) != null) {
                    failed(id, errorCode(exception), String.valueOf(exception.getMessage()));
                }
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
            readBody(response);
            url = new URL(response.getURL(), location).toString();
            if (!keepsMethod && !method.equals("HEAD")) {
                method = "GET";
                body = new byte[0];
            }
            return true;
        }

        private static byte[] readBody(HttpURLConnection response) throws IOException {
            InputStream stream = response.getResponseCode() >= 400
                    ? response.getErrorStream()
                    : response.getInputStream();
            if (stream == null) {
                return new byte[0];
            }
            try (InputStream in = stream) {
                ByteArrayOutputStream content =
                        new ByteArrayOutputStream(Math.max(response.getContentLength(), 1024));
                byte[] buffer = new byte[16 << 10];
                for (int count = in.read(buffer); count >= 0; count = in.read(buffer)) {
                    content.write(buffer, 0, count);
                }
                return content.toByteArray();
            }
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

        private static int errorCode(Exception exception) {
            if (exception instanceof MalformedURLException
                    || exception instanceof IllegalArgumentException) {
                return INVALID_URL;
            } else if (exception instanceof UnknownHostException
                    || exception instanceof ConnectException
                    || exception instanceof NoRouteToHostException) {
                return UNREACHABLE;
            } else if (exception instanceof SocketTimeoutException) {
                return TIMED_OUT;
            } else if (exception instanceof SSLException
                    || exception instanceof UnknownServiceException) {
                return UNTRUSTED;
            }
            return OTHER;
        }
    }
}
