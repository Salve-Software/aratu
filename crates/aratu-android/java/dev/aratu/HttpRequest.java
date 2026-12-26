package dev.aratu;

import java.net.MalformedURLException;
import java.net.URL;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Set;

/** What native code asks {@link HttpClient} for. */
final class HttpRequest {
    static final int MAX_REDIRECTS = 20;

    private static final Set<String> CREDENTIALS = Set.of("authorization", "cookie");
    private static final Set<String> ABOUT_THE_BODY = Set.of("content-type", "content-length",
            "content-encoding", "content-language", "content-location");

    final String method;
    final String url;
    final String[] headers;
    final byte[] body;
    final int timeoutMillis;

    HttpRequest(String method, String url, String[] headers, byte[] body, int timeoutMillis) {
        this.method = method;
        this.url = url;
        this.headers = headers;
        this.body = body;
        this.timeoutMillis = timeoutMillis;
    }

    private static String[] without(String[] headers, Set<String> names) {
        List<String> kept = new ArrayList<>();
        for (int at = 0; at + 1 < headers.length; at += 2) {
            if (!names.contains(headers[at].toLowerCase(Locale.ROOT))) {
                kept.add(headers[at]);
                kept.add(headers[at + 1]);
            }
        }
        return kept.toArray(new String[0]);
    }

    URL address() throws MalformedURLException {
        URL address = new URL(url);
        boolean isWeb = address.getProtocol().equals("http")
                || address.getProtocol().equals("https");
        if (!isWeb || address.getHost().isEmpty()) {
            throw new MalformedURLException(url);
        }
        return address;
    }

    private static int portOf(URL address) {
        return address.getPort() < 0 ? address.getDefaultPort() : address.getPort();
    }

    private static boolean haveOneServer(URL one, URL other) {
        return one.getProtocol().equals(other.getProtocol())
                && one.getHost().equalsIgnoreCase(other.getHost())
                && portOf(one) == portOf(other);
    }

    static boolean isRedirect(int status) {
        return status == 301 || status == 302 || status == 303 || status == 307 || status == 308;
    }

    private boolean becomesGet(int status) {
        if (status == 303) {
            return !method.equals("GET") && !method.equals("HEAD");
        }
        return method.equals("POST") && (status == 301 || status == 302);
    }

    HttpRequest redirected(int status, String location) throws MalformedURLException {
        URL from = address();
        URL to = new URL(from, location);
        String[] kept = haveOneServer(from, to) ? headers : without(headers, CREDENTIALS);
        if (becomesGet(status)) {
            kept = without(kept, ABOUT_THE_BODY);
            return new HttpRequest("GET", to.toString(), kept, new byte[0], timeoutMillis);
        }
        return new HttpRequest(method, to.toString(), kept, body, timeoutMillis);
    }
}
