package dev.aratu;

import android.security.NetworkSecurityPolicy;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.UnknownServiceException;
import java.util.Map;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.LinkedBlockingQueue;
import javax.net.ssl.SSLParameters;
import javax.net.ssl.SSLSocket;
import javax.net.ssl.SSLSocketFactory;

/** Connections for the WebSockets of native code; each has a thread that reads and one that writes. */
final class SocketClient {
    private static final Map<Long, Connection> CONNECTIONS = new ConcurrentHashMap<>();

    private SocketClient() {}

    static void open(long id, String host, int port, boolean isSecure, int timeoutMillis,
            byte[] firstBytes) {
        Connection connection = new Connection(id, host, port, isSecure, timeoutMillis);
        CONNECTIONS.put(id, connection);
        connection.outgoing.add(firstBytes);
        connection.reader.start();
    }

    static void send(long id, byte[] bytes) {
        Connection connection = CONNECTIONS.get(id);
        if (connection != null) {
            connection.outgoing.add(bytes);
        }
    }

    static void closeAfterWrites(long id) {
        Connection connection = CONNECTIONS.remove(id);
        if (connection != null) {
            connection.outgoing.add(Connection.END);
        }
    }

    private static native void received(long id, byte[] buffer, int count);

    private static native void ended(long id, int error, String message);

    private static final class Connection {
        private static final byte[] END = new byte[0];
        private static final int BUFFER_BYTES = 16 << 10;
        private static final long CLOSE_TIMEOUT_MILLIS = 3000;

        private final BlockingQueue<byte[]> outgoing = new LinkedBlockingQueue<>();
        private final Thread reader = new Thread(this::run, "aratu-socket");
        private final long id;
        private final String host;
        private final int port;
        private final boolean isSecure;
        private final int timeoutMillis;

        Connection(long id, String host, int port, boolean isSecure, int timeoutMillis) {
            this.id = id;
            this.host = host;
            this.port = port;
            this.isSecure = isSecure;
            this.timeoutMillis = timeoutMillis;
        }

        private void run() {
            try (Socket socket = connect()) {
                new Thread(() -> writeTo(socket), "aratu-socket-writer").start();
                InputStream in = socket.getInputStream();
                byte[] buffer = new byte[BUFFER_BYTES];
                for (int count = in.read(buffer); count >= 0; count = in.read(buffer)) {
                    socket.setSoTimeout(0);
                    received(id, buffer, count);
                }
                end(NetworkErrors.OTHER, "the connection was lost");
            } catch (IOException | IllegalArgumentException | SecurityException exception) {
                end(NetworkErrors.codeOf(exception), String.valueOf(exception.getMessage()));
            } finally {
                outgoing.add(END);
            }
        }

        private void end(int error, String message) {
            if (CONNECTIONS.remove(id) != null) {
                ended(id, error, message);
            }
        }

        private Socket connect() throws IOException {
            if (!isSecure && !NetworkSecurityPolicy.getInstance()
                    .isCleartextTrafficPermitted(host)) {
                throw new UnknownServiceException("no permission to send in the clear to " + host);
            }
            Socket socket = new Socket();
            socket.setTcpNoDelay(true);
            socket.connect(new InetSocketAddress(host, port), timeoutMillis);
            if (!CONNECTIONS.containsKey(id)) {
                socket.close();
                throw new IOException("closed before it was open");
            }
            socket.setSoTimeout(timeoutMillis);
            return isSecure ? secure(socket) : socket;
        }

        private Socket secure(Socket socket) throws IOException {
            SSLSocketFactory factory = (SSLSocketFactory) SSLSocketFactory.getDefault();
            SSLSocket secure = (SSLSocket) factory.createSocket(socket, host, port, true);
            requireCertificateForHost(secure);
            secure.startHandshake();
            return secure;
        }

        private static void requireCertificateForHost(SSLSocket socket) {
            SSLParameters parameters = socket.getSSLParameters();
            parameters.setEndpointIdentificationAlgorithm("HTTPS");
            socket.setSSLParameters(parameters);
        }

        private void writeTo(Socket socket) {
            try (OutputStream out = socket.getOutputStream()) {
                for (byte[] bytes = outgoing.take(); bytes != END; bytes = outgoing.take()) {
                    out.write(bytes);
                }
                reader.join(CLOSE_TIMEOUT_MILLIS);
            } catch (IOException | InterruptedException theReaderTells) {}
        }
    }
}
