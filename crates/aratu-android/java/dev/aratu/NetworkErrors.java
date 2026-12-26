package dev.aratu;

import java.net.ConnectException;
import java.net.MalformedURLException;
import java.net.NoRouteToHostException;
import java.net.SocketTimeoutException;
import java.net.UnknownHostException;
import java.net.UnknownServiceException;
import javax.net.ssl.SSLException;

/** The numbers by which native code knows why a connection failed. */
final class NetworkErrors {
    static final int NONE = 0;
    private static final int INVALID_URL = 1;
    private static final int UNREACHABLE = 2;
    private static final int TIMED_OUT = 3;
    private static final int UNTRUSTED = 4;
    static final int OTHER = 5;

    private NetworkErrors() {}

    static int codeOf(Exception exception) {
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
                || exception instanceof UnknownServiceException
                || String.valueOf(exception.getMessage()).startsWith("Cleartext HTTP traffic")) {
            return UNTRUSTED;
        }
        return OTHER;
    }
}
