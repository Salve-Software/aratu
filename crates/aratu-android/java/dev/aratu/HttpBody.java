package dev.aratu;

import java.io.IOException;
import java.io.OutputStream;
import java.nio.ByteBuffer;

/** What is sent with a request, given part by part, so that none of it is whole in the heap. */
interface HttpBody {
    int PART_BYTES = 64 << 10;

    HttpBody EMPTY = new HttpBody() {
        @Override
        public long length() {
            return 0;
        }

        @Override
        public int read(long offset, ByteBuffer into) {
            return 0;
        }
    };

    long length();

    // Moves the position of the buffer by the count that it returns, which is 0 only at the end.
    int read(long offset, ByteBuffer into) throws IOException;

    default void writeTo(OutputStream out) throws IOException {
        byte[] part = new byte[(int) Math.min(length(), PART_BYTES)];
        ByteBuffer buffer = ByteBuffer.allocateDirect(part.length);
        for (long offset = 0; offset < length();) {
            buffer.clear();
            int count = read(offset, buffer);
            buffer.flip();
            buffer.get(part, 0, count);
            out.write(part, 0, count);
            offset += count;
        }
    }
}
