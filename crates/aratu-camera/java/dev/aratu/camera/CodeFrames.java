package dev.aratu.camera;

import android.graphics.ImageFormat;
import android.media.Image;
import android.media.ImageReader;
import android.os.Handler;
import android.os.SystemClock;
import android.util.Size;
import android.view.Surface;

import java.nio.ByteBuffer;

/** Frames of a camera that Rust searches for codes, which is some of them: a hand is not faster than that. */
final class CodeFrames implements ImageReader.OnImageAvailableListener {
    private static final long MILLIS_BETWEEN = 80;
    private final ImageReader reader;
    private final long watch;
    private long lastMillis;

    CodeFrames(Size size, long watch, Handler handler) {
        this.watch = watch;
        reader = ImageReader.newInstance(size.getWidth(), size.getHeight(),
                ImageFormat.YUV_420_888, 2);
        reader.setOnImageAvailableListener(this, handler);
    }

    private static native void read(long watch, ByteBuffer luma, int width, int height, int stride);

    Surface surface() {
        return reader.getSurface();
    }

    void close() {
        reader.close();
    }

    @Override
    public void onImageAvailable(ImageReader reader) {
        try (Image image = reader.acquireLatestImage()) {
            long now = SystemClock.uptimeMillis();
            if (image == null || now - lastMillis < MILLIS_BETWEEN) {
                return;
            }
            lastMillis = now;
            Image.Plane luma = image.getPlanes()[0];
            read(watch, luma.getBuffer(), image.getWidth(), image.getHeight(), luma.getRowStride());
        }
    }
}
