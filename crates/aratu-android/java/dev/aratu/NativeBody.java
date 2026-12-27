package dev.aratu;

import java.io.IOException;
import java.nio.ByteBuffer;

/** A body that native code has, in its memory or in files. */
final class NativeBody implements HttpBody {
    private final long id;
    private final long length;

    NativeBody(long id, long length) {
        this.id = id;
        this.length = length;
    }

    @Override
    public long length() {
        return length;
    }

    // Native code finds the memory of a direct buffer only.
    @Override
    public int read(long offset, ByteBuffer into) throws IOException {
        ByteBuffer direct =
                into.isDirect() ? into : ByteBuffer.allocateDirect(into.remaining());
        int count = HttpClient.readBody(
                id, offset, direct, direct.position(), direct.remaining());
        if (count <= 0) {
            throw new IOException("the body cannot be read");
        }
        direct.position(direct.position() + count);
        if (direct != into) {
            direct.flip();
            into.put(direct);
        }
        return count;
    }
}
