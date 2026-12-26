package dev.aratu;

import java.net.MalformedURLException;
import java.net.URL;

/** What native code asks {@link HttpClient} for. */
final class HttpRequest {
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

    URL address() throws MalformedURLException {
        URL address = new URL(url);
        boolean isWeb = address.getProtocol().equals("http")
                || address.getProtocol().equals("https");
        if (!isWeb || address.getHost().isEmpty()) {
            throw new MalformedURLException(url);
        }
        return address;
    }

    private static boolean keepsMethod(int status) {
        return status == 307 || status == 308;
    }

    static boolean isRedirect(int status) {
        return keepsMethod(status) || status == 301 || status == 302 || status == 303;
    }

    HttpRequest redirected(int status, String location) throws MalformedURLException {
        String next = new URL(address(), location).toString();
        if (keepsMethod(status) || method.equals("HEAD")) {
            return new HttpRequest(method, next, headers, body, timeoutMillis);
        }
        return new HttpRequest("GET", next, headers, new byte[0], timeoutMillis);
    }
}
