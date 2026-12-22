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

/**
 * HTTP for native code, through the system's own connections, which it reuses, and its cache on
 * disk. Each request takes a thread while it lasts, and the threads leave once there are none.
 */
final class Net {
    private static final int THREADS = 16;
    private static final int REDIRECTS = 20;
    private static final long KEPT_BYTES = 64L << 20;

    // The numbers of `aratu_net::Error`, as native code reads them.
    private static final int NO_ADDRESS = 1;
    private static final int UNREACHABLE = 2;
    private static final int TIMED_OUT = 3;
    private static final int UNTRUSTED = 4;
    private static final int BROKEN = 5;

    private static final ThreadPoolExecutor POOL = threads(THREADS);
    /** Closes connections, for which a thread of the pool may be waiting. */
    private static final ThreadPoolExecutor CLOSER = threads(1);
    private static final Map<Long, Sent> ONGOING = new ConcurrentHashMap<>();

    private Net() {}

    private static ThreadPoolExecutor threads(int most) {
        ThreadPoolExecutor threads = new ThreadPoolExecutor(
                most, most, 5, TimeUnit.SECONDS, new LinkedBlockingQueue<>(),
                work -> new Thread(work, "aratu-net"));
        threads.allowCoreThreadTimeOut(true);
        return threads;
    }

    static void send(Context context, long number, String method, String url, String[] headers,
            byte[] body, int timeout) {
        Sent sent = new Sent(context, number, method, url, headers, body, timeout);
        ONGOING.put(number, sent);
        POOL.execute(sent);
    }

    static void giveUp(long number) {
        Sent sent = ONGOING.remove(number);
        if (sent != null) {
            sent.giveUp();
        }
    }

    /** Hears an answer, or why there is none; registered by native code. */
    private static native void answered(
            long number, int status, String[] headers, byte[] body, int problem, String what);

    private static synchronized void keepAnswers(Context context) {
        if (HttpResponseCache.getInstalled() == null) {
            try {
                HttpResponseCache.install(new File(context.getCacheDir(), "http"), KEPT_BYTES);
            } catch (IOException noRoom) {
                // Everything is asked for again.
            }
        }
    }

    private static final class Sent implements Runnable {
        private final Context context;
        private final long number;
        private final String[] headers;
        private final int timeout;
        private String method;
        private String url;
        private byte[] body;
        private volatile HttpURLConnection connection;
        private volatile boolean isGivenUp;

        Sent(Context context, long number, String method, String url, String[] headers,
                byte[] body, int timeout) {
            this.context = context.getApplicationContext();
            this.number = number;
            this.method = method;
            this.url = url;
            this.headers = headers;
            this.body = body;
            this.timeout = timeout;
        }

        void giveUp() {
            isGivenUp = true;
            HttpURLConnection connection = this.connection;
            if (connection != null) {
                CLOSER.execute(connection::disconnect);
            }
        }

        @Override
        public void run() {
            try {
                keepAnswers(context);
                HttpURLConnection answer = ask();
                for (int hops = 0; hops < REDIRECTS && isSentElsewhere(answer); hops++) {
                    answer = ask();
                }
                byte[] read = read(answer);
                tell(answer.getResponseCode(), headersOf(answer), read, 0, "");
            } catch (IOException | IllegalArgumentException | SecurityException problem) {
                String what = String.valueOf(problem.getMessage());
                tell(0, new String[0], new byte[0], numberOf(problem), what);
            }
        }

        private void tell(int status, String[] headers, byte[] body, int problem, String what) {
            if (ONGOING.remove(number) != null) {
                answered(number, status, headers, body, problem, what);
            }
        }

        /** Sends the request, and waits for the answer to begin. */
        private HttpURLConnection ask() throws IOException {
            URL address = new URL(url);
            URLConnection opened = address.openConnection();
            if (!(opened instanceof HttpURLConnection) || address.getHost().isEmpty()) {
                throw new MalformedURLException(url);
            }
            HttpURLConnection asked = (HttpURLConnection) opened;
            asked.setInstanceFollowRedirects(false);
            asked.setConnectTimeout(timeout);
            asked.setReadTimeout(timeout);
            asked.setRequestMethod(method);
            for (int at = 0; at + 1 < headers.length; at += 2) {
                asked.addRequestProperty(headers[at], headers[at + 1]);
            }
            connection = asked;
            if (isGivenUp) {
                throw new IOException("given up");
            }
            if (body.length > 0) {
                asked.setDoOutput(true);
                asked.setFixedLengthStreamingMode(body.length);
                try (OutputStream out = asked.getOutputStream()) {
                    out.write(body);
                }
            }
            asked.getResponseCode();
            return asked;
        }

        /** Takes the address an answer names instead of its own, if it does, to be asked next. */
        private boolean isSentElsewhere(HttpURLConnection answer) throws IOException {
            int status = answer.getResponseCode();
            String place = answer.getHeaderField("Location");
            boolean isKept = status == 307 || status == 308;
            if (place == null || !(isKept || status == 301 || status == 302 || status == 303)) {
                return false;
            }
            read(answer);
            url = new URL(answer.getURL(), place).toString();
            if (!isKept && !method.equals("HEAD")) {
                method = "GET";
                body = new byte[0];
            }
            return true;
        }

        private static byte[] read(HttpURLConnection answer) throws IOException {
            InputStream stream = answer.getResponseCode() >= 400
                    ? answer.getErrorStream() : answer.getInputStream();
            if (stream == null) {
                return new byte[0];
            }
            try (InputStream in = stream) {
                ByteArrayOutputStream read =
                        new ByteArrayOutputStream(Math.max(answer.getContentLength(), 1024));
                byte[] some = new byte[16 << 10];
                for (int count = in.read(some); count >= 0; count = in.read(some)) {
                    read.write(some, 0, count);
                }
                return read.toByteArray();
            }
        }

        private static String[] headersOf(HttpURLConnection answer) {
            List<String> told = new ArrayList<>();
            for (Map.Entry<String, List<String>> header : answer.getHeaderFields().entrySet()) {
                if (header.getKey() != null) {
                    told.add(header.getKey());
                    told.add(String.join(", ", header.getValue()));
                }
            }
            return told.toArray(new String[0]);
        }

        private static int numberOf(Exception problem) {
            if (problem instanceof MalformedURLException
                    || problem instanceof IllegalArgumentException) {
                return NO_ADDRESS;
            } else if (problem instanceof UnknownHostException
                    || problem instanceof ConnectException
                    || problem instanceof NoRouteToHostException) {
                return UNREACHABLE;
            } else if (problem instanceof SocketTimeoutException) {
                return TIMED_OUT;
            } else if (problem instanceof SSLException
                    || problem instanceof UnknownServiceException) {
                return UNTRUSTED;
            }
            return BROKEN;
        }
    }
}
