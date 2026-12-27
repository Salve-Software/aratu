package dev.aratu;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.util.Arrays;

/** A body that comes in parts of any size. It needs no phone: `scripts/check_java.sh`. */
final class HttpBodyTest {
    private HttpBodyTest() {}

    public static void main(String[] arguments) throws IOException {
        for (int length : new int[] {0, 1, HttpBody.PART_BYTES, 3 * HttpBody.PART_BYTES + 7}) {
            byte[] whole = new byte[length];
            for (int at = 0; at < length; at++) {
                whole[at] = (byte) (at * 7);
            }
            for (int most : new int[] {1_000, HttpBody.PART_BYTES}) {
                ByteArrayOutputStream sent = new ByteArrayOutputStream();
                bodyOf(whole, most).writeTo(sent);
                if (!Arrays.equals(sent.toByteArray(), whole)) {
                    throw new AssertionError(length + " bytes, in parts of " + most);
                }
            }
        }
        if (HttpBody.EMPTY.length() != 0) {
            throw new AssertionError("an empty body has a length");
        }
    }

    private static HttpBody bodyOf(byte[] whole, int most) {
        return new HttpBody() {
            @Override
            public long length() {
                return whole.length;
            }

            @Override
            public int read(long offset, ByteBuffer into) {
                int left = whole.length - (int) offset;
                int count = Math.min(Math.min(most, left), into.remaining());
                into.put(whole, (int) offset, count);
                return count;
            }
        };
    }
}
