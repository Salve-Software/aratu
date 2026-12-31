package dev.aratu.tests;

import android.os.Build;
import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.function.BooleanSupplier;

/** Brings a film with the `services` example from a slow server of the test, and ends the app in between. */
public final class TransfersTest extends ServicesTest {
    private static final String ROW = "Bring a film from there";
    private static final String FILM = "local/films/trailer.mp4";
    private static final int LENGTH = 3_000_000;
    private static final int STEP = 20_000;
    private static final long STEP_MILLIS = 20;
    // Of the jobs that see to the transfers which have a title.
    private static final int JOB = 0x41720000 + 1;

    private final List<Integer> starts = new CopyOnWriteArrayList<>();
    private volatile int sent;

    @Override
    protected void runTests() {
        try (ServerSocket server = new ServerSocket(0, 8, InetAddress.getByName("127.0.0.1"))) {
            new Thread(() -> serve(server)).start();
            openApp();
            bring("http://127.0.0.1:" + server.getLocalPort() + "/film");
            endAppInBetween();
            findFilm();
        } catch (IOException unexpected) {
            throw new AssertionError(unexpected);
        }
    }

    private void bring(String address) {
        reveal(ROW);
        write(findFirst(AccessibilityNodeInfo::isEditable), address);
        waitFor("the address", () -> findText(address));
        open(ROW);
        waitUntil("some of it is there", () -> sent > LENGTH / 4);
        check("the system knows of it", isInJobs());
    }

    private void endAppInBetween() {
        press(KeyEvent.KEYCODE_HOME);
        waitUntil("the app has ended", this::isEnded);
        SystemClock.sleep(SETTLING_MILLIS);
        int before = sent;
        check("not all was sent", before < LENGTH);
        shell("cmd jobscheduler run -f " + app + " " + JOB);
        waitUntil("the system goes on with it", () -> starts.size() == 2);
        check("from what was there", starts.get(1) > 0);
        waitUntil("the rest is sent", () -> starts.get(1) + sent >= LENGTH);
        waitUntil("no job is left", () -> !isInJobs());
    }

    private boolean isEnded() {
        boolean canStop = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU;
        shell((canStop ? "am stop-app " : "am crash ") + app);
        return shell("pidof " + app).trim().isEmpty();
    }

    private void findFilm() {
        comeBackToApp();
        AccessibilityNodeInfo film = reveal(FILM);
        check("the film is there: " + textOf(film), textOf(film).contains(" 3000 kB, tap to forget"));
        open(FILM);
        waitFor("it to be gone", () -> findFirst(node -> textOf(node).startsWith(FILM)) == null
                ? findFirst(node -> true) : null);
    }

    private boolean isInJobs() {
        return shell("cmd jobscheduler get-job-state " + app + " " + JOB).matches("(?s).*(active|pending|waiting).*");
    }

    private void waitUntil(String what, BooleanSupplier isSo) {
        long deadline = SystemClock.uptimeMillis() + TIMEOUT_MILLIS * 2;
        while (!isSo.getAsBoolean()) {
            if (SystemClock.uptimeMillis() > deadline) {
                throw new AssertionError("timed out waiting until " + what);
            }
            SystemClock.sleep(50);
        }
        check(what, true);
    }

    private void serve(ServerSocket server) {
        while (!server.isClosed()) {
            try (Socket client = server.accept()) {
                answer(client);
            } catch (IOException hungUp) {
                continue;
            }
        }
    }

    private void answer(Socket client) throws IOException {
        BufferedReader asked = new BufferedReader(
                new InputStreamReader(client.getInputStream(), StandardCharsets.US_ASCII));
        int start = 0;
        for (String line = asked.readLine(); line != null && !line.isEmpty(); line = asked.readLine()) {
            if (line.toLowerCase().startsWith("range: bytes=")) {
                start = Integer.parseInt(line.substring(13, line.length() - 1));
            }
        }
        sent = 0;
        starts.add(start);
        String status = start == 0 ? "200 OK" : "206 Part\r\nContent-Range: bytes "
                + start + "-" + (LENGTH - 1) + "/" + LENGTH;
        OutputStream out = client.getOutputStream();
        out.write(("HTTP/1.1 " + status + "\r\nETag: \"film\"\r\nContent-Length: "
                + (LENGTH - start) + "\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.US_ASCII));
        byte[] part = new byte[STEP];
        for (int left = LENGTH - start; left > 0; left -= STEP) {
            out.write(part, 0, Math.min(STEP, left));
            sent += Math.min(STEP, left);
            SystemClock.sleep(STEP_MILLIS);
        }
    }
}
