package dev.aratu.tests;

import java.io.IOException;
import java.io.InputStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * The site of a harbor, and another site by the name localhost. It keeps what it was asked, and knows the visitors
 * that it counted, and not one of an earlier test.
 */
final class PageServer implements AutoCloseable {
    private static final String END_OF_HEAD = "\r\n\r\n";
    private static final String LENGTH = "content-length: ";
    private static final Pattern VISITOR = Pattern.compile("\r\ncookie: visitor=(\\d+)", Pattern.CASE_INSENSITIVE);

    final List<String> asked = new CopyOnWriteArrayList<>();
    volatile int visits;
    private final ServerSocket socket;
    volatile int visitors;

    PageServer() throws IOException {
        socket = new ServerSocket(0, 16, InetAddress.getByName("127.0.0.1"));
        new Thread(this::serve).start();
    }

    String harbor() {
        return "http://127.0.0.1:" + socket.getLocalPort();
    }

    String elsewhere() {
        return "http://localhost:" + socket.getLocalPort();
    }

    @Override
    public void close() throws IOException {
        socket.close();
    }

    private void serve() {
        while (!socket.isClosed()) {
            try {
                Socket client = socket.accept();
                new Thread(() -> answer(client)).start();
            } catch (IOException closed) {
                return;
            }
        }
    }

    private void answer(Socket client) {
        try (client) {
            String request = read(client.getInputStream());
            if (!request.isEmpty()) {
                asked.add(request);
                client.getOutputStream().write(answerTo(request).getBytes(StandardCharsets.UTF_8));
            }
        } catch (IOException hungUp) {
            asked.add("nothing: " + hungUp);
        }
    }

    private static String read(InputStream in) throws IOException {
        StringBuilder request = new StringBuilder();
        int length = -1;
        while (length < 0 || request.length() < length) {
            int next = in.read();
            if (next < 0) {
                break;
            }
            request.append((char) next);
            if (length < 0 && request.toString().endsWith(END_OF_HEAD)) {
                length = request.length() + lengthOfBody(request.toString());
            }
        }
        return request.toString();
    }

    private static int lengthOfBody(String head) {
        for (String line : head.split("\r\n")) {
            if (line.toLowerCase().startsWith(LENGTH)) {
                return Integer.parseInt(line.substring(LENGTH.length()));
            }
        }
        return 0;
    }

    private synchronized String answerTo(String request) {
        String path = request.split(" ")[1];
        switch (path) {
            case "/":
                return harborFor(request);
            case "/leave":
                return page("302 Found", "Location: " + elsewhere() + "/there\r\n", "");
            case "/moved":
                return page("307 Moved", "Location: " + elsewhere() + "/there\r\n", "");
            case "/pier":
                return page("200 OK", "", "<title>Pier</title><meta name=viewport content='width=device-width'>"
                        + "<p>The pier is long</p><p style='height: 1200px'>");
            case "/quay":
                return page("200 OK", "", "<title>Quay</title><meta name=viewport content='width=device-width'>"
                        + "<p>The quay is longer</p><p style='height: 600px'><p id=buoy style='height: 2000px'>");
            case "/there":
            case "/frame":
            case "/check":
                return page("200 OK", "", "<title>There</title><p>This is " + path + "</p>");
            default:
                return page("404 Not Found", "", "<title>Fog</title><p>Nothing is here</p>");
        }
    }

    private String harborFor(String request) {
        Matcher cookie = VISITOR.matcher(request);
        int number = cookie.find() ? Integer.parseInt(cookie.group(1)) : 0;
        boolean isKnown = number > 0 && number <= visitors;
        String newCookie = isKnown ? "" : "Set-Cookie: visitor=" + ++visitors + "; Max-Age=600\r\n";
        visits++;
        return page("200 OK", newCookie, harborPage(isKnown ? "visitor " + number : "nobody"));
    }

    private String harborPage(String visitor) {
        return "<title>Harbor</title><meta name=viewport content='width=device-width'>"
                + "<p>Visit " + visits + "</p><p>Known as " + visitor + "</p>"
                + "<p id=found></p><script>found.textContent = 'Found ' + (localStorage.boat || 'nothing');"
                + "localStorage.boat = 'a boat'</script>"
                + "<p><a href='/leave'>Leave by a redirect</a></p>"
                + "<p><a target=_blank href='" + elsewhere() + "/there'>Leave by a window</a></p>"
                + "<form method=post action='" + elsewhere() + "/there'><button>Leave by a form</button></form>"
                + "<form method=post action='/moved'><button>Leave by a form sent on</button></form>"
                + "<iframe src='" + elsewhere() + "/frame'></iframe>";
    }

    private static String page(String status, String headers, String body) {
        return "HTTP/1.1 " + status + "\r\nContent-Type: text/html; charset=utf-8\r\n" + headers
                + "Content-Length: " + body.length() + "\r\nConnection: close" + END_OF_HEAD + body;
    }
}
