package dev.aratu.camera;

import android.Manifest;
import android.content.Context;
import android.content.pm.PackageManager;
import android.graphics.ImageFormat;
import android.hardware.camera2.CameraAccessException;
import android.hardware.camera2.CameraCaptureSession;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraDevice;
import android.hardware.camera2.CameraManager;
import android.hardware.camera2.CaptureRequest;
import android.hardware.camera2.params.OutputConfiguration;
import android.hardware.camera2.params.SessionConfiguration;
import android.hardware.camera2.params.StreamConfigurationMap;
import android.media.Image;
import android.media.ImageReader;
import android.os.Handler;
import android.os.HandlerThread;
import android.util.Log;
import android.util.Size;
import android.view.Display;
import android.view.Surface;
import android.view.SurfaceHolder;

import java.io.File;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.channels.FileChannel;
import java.nio.file.StandardOpenOption;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Comparator;
import java.util.List;
import java.util.function.Consumer;

/** One camera and what it sends to: a preview and photos. Its state is of a thread of its own. */
final class CameraSession {
    private static final String TAG = "Aratu";
    private static final int LONGEST_PREVIEW_SIDE = 1920;
    private static final int LONGEST_FRAME_SIDE = 1440;
    private static final int[] DEGREES = {0, 90, 180, 270};
    private static final Handler HANDLER = createHandler();

    final Size previewSize;
    private final Context context;
    private final CameraManager manager;
    private final String id;
    private final boolean isFront;
    private final int sensorDegrees;
    private final boolean hasFlash;
    private final ImageReader photos;
    private final Size frameSize;
    private CameraDevice device;
    private CameraCaptureSession capture;
    private Surface preview;
    private CodeFrames frames;
    private long watch;
    private boolean isTorchOn;
    private boolean isWanted;
    private Consumer<String> onTaken;

    private CameraSession(Context context, CameraManager manager, String id, boolean isFront)
            throws CameraAccessException {
        CameraCharacteristics camera = manager.getCameraCharacteristics(id);
        StreamConfigurationMap sizes =
                camera.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP);
        this.context = context;
        this.manager = manager;
        this.id = id;
        this.isFront = isFront;
        sensorDegrees = camera.get(CameraCharacteristics.SENSOR_ORIENTATION);
        hasFlash = Boolean.TRUE.equals(camera.get(CameraCharacteristics.FLASH_INFO_AVAILABLE));
        Size photo = largest(sizes.getOutputSizes(ImageFormat.JPEG), Integer.MAX_VALUE, null);
        previewSize = largest(sizes.getOutputSizes(SurfaceHolder.class), LONGEST_PREVIEW_SIDE,
                photo);
        frameSize = largest(sizes.getOutputSizes(ImageFormat.YUV_420_888), LONGEST_FRAME_SIDE,
                previewSize);
        photos = ImageReader.newInstance(photo.getWidth(), photo.getHeight(), ImageFormat.JPEG, 2);
        photos.setOnImageAvailableListener(this::savePhoto, HANDLER);
    }

    private static Handler createHandler() {
        HandlerThread thread = new HandlerThread("aratu-camera");
        thread.start();
        return new Handler(thread.getLooper());
    }

    static CameraSession find(Context context, boolean isFront) {
        CameraManager manager = context.getSystemService(CameraManager.class);
        int facing = isFront ? CameraCharacteristics.LENS_FACING_FRONT
                : CameraCharacteristics.LENS_FACING_BACK;
        try {
            for (String id : manager.getCameraIdList()) {
                Integer known = manager.getCameraCharacteristics(id)
                        .get(CameraCharacteristics.LENS_FACING);
                if (known != null && known == facing) {
                    return new CameraSession(context, manager, id, isFront);
                }
            }
        } catch (CameraAccessException error) {
            Log.w(TAG, "cannot read the cameras", error);
        }
        return null;
    }

    private static Size largest(Size[] sizes, int longestSide, Size likeThis) {
        Comparator<Size> byArea =
                Comparator.comparingLong(size -> (long) size.getWidth() * size.getHeight());
        Comparator<Size> byAspect = Comparator.comparingDouble(size -> likeThis == null ? 0
                : -Math.abs(aspectOf(size) - aspectOf(likeThis)));
        return Arrays.stream(sizes).filter(size -> size.getWidth() <= longestSide)
                .max(byAspect.thenComparing(byArea)).orElse(sizes[0]);
    }

    private static double aspectOf(Size size) {
        return (double) size.getWidth() / size.getHeight();
    }

    float aspectOnDisplay(Display display) {
        boolean isTurned = (sensorDegrees - degreesOf(display)) % 180 != 0;
        double aspect = aspectOf(previewSize);
        return (float) (isTurned ? 1 / aspect : aspect);
    }

    private static int degreesOf(Display display) {
        return display == null ? 0 : DEGREES[display.getRotation()];
    }

    void open(Surface surface, boolean torch) {
        HANDLER.post(() -> {
            preview = surface;
            isTorchOn = torch;
            isWanted = true;
            if (device == null) {
                openDevice();
            }
        });
    }

    private void openDevice() {
        if (context.checkSelfPermission(Manifest.permission.CAMERA)
                != PackageManager.PERMISSION_GRANTED) {
            Log.w(TAG, "the camera is not allowed");
            return;
        }
        try {
            manager.openCamera(id, new DeviceListener(), HANDLER);
        } catch (CameraAccessException | IllegalArgumentException error) {
            Log.w(TAG, "cannot open the camera", error);
        }
    }

    void close() {
        HANDLER.post(() -> {
            isWanted = false;
            answer(null);
            if (device != null) {
                device.close();
            }
            device = null;
            capture = null;
            closeFrames();
        });
    }

    private void closeFrames() {
        if (frames != null) {
            frames.close();
        }
        frames = null;
    }

    void setWatch(long number) {
        HANDLER.post(() -> {
            if (number == watch) {
                return;
            }
            watch = number;
            if (device != null) {
                startCapture();
            }
        });
    }

    void setTorch(boolean isOn) {
        HANDLER.post(() -> {
            isTorchOn = isOn;
            startPreview();
        });
    }

    void takePhoto(Display display, Consumer<String> onTaken) {
        int screen = degreesOf(display);
        int turn = isFront ? sensorDegrees + screen : sensorDegrees - screen + 360;
        HANDLER.post(() -> {
            answer(null);
            this.onTaken = onTaken;
            if (device == null || capture == null) {
                answer(null);
                return;
            }
            try {
                CaptureRequest.Builder request = request(CameraDevice.TEMPLATE_STILL_CAPTURE,
                        photos.getSurface());
                request.set(CaptureRequest.JPEG_ORIENTATION, turn % 360);
                capture.capture(request.build(), null, HANDLER);
            } catch (CameraAccessException | IllegalStateException error) {
                Log.w(TAG, "cannot take the photo", error);
                answer(null);
            }
        });
    }

    private CaptureRequest.Builder request(int template, Surface target)
            throws CameraAccessException {
        CaptureRequest.Builder request = device.createCaptureRequest(template);
        request.addTarget(target);
        request.set(CaptureRequest.CONTROL_AF_MODE,
                CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE);
        if (hasFlash) {
            request.set(CaptureRequest.FLASH_MODE, isTorchOn
                    ? CaptureRequest.FLASH_MODE_TORCH : CaptureRequest.FLASH_MODE_OFF);
        }
        return request;
    }

    private void startPreview() {
        if (capture == null || preview == null || !preview.isValid()) {
            return;
        }
        try {
            CaptureRequest.Builder request = request(CameraDevice.TEMPLATE_PREVIEW, preview);
            if (frames != null) {
                request.addTarget(frames.surface());
            }
            capture.setRepeatingRequest(request.build(), null, HANDLER);
        } catch (CameraAccessException | IllegalStateException error) {
            Log.w(TAG, "cannot start the preview", error);
        }
    }

    private void startCapture() {
        List<OutputConfiguration> outputs = new ArrayList<>();
        outputs.add(new OutputConfiguration(preview));
        outputs.add(new OutputConfiguration(photos.getSurface()));
        closeFrames();
        if (watch != 0) {
            frames = new CodeFrames(frameSize, watch, HANDLER);
            outputs.add(new OutputConfiguration(frames.surface()));
        }
        try {
            device.createCaptureSession(new SessionConfiguration(
                    SessionConfiguration.SESSION_REGULAR, outputs, HANDLER::post,
                    new CaptureListener()));
        } catch (CameraAccessException | IllegalArgumentException error) {
            Log.w(TAG, "cannot use the camera", error);
        }
    }

    private void savePhoto(ImageReader reader) {
        try (Image image = reader.acquireLatestImage()) {
            if (image == null) {
                return;
            }
            ByteBuffer jpeg = image.getPlanes()[0].getBuffer();
            File directory = new File(context.getCacheDir(), "photos");
            directory.mkdirs();
            File file = new File(directory, System.currentTimeMillis() + ".jpg");
            try (FileChannel output = FileChannel.open(file.toPath(),
                    StandardOpenOption.CREATE, StandardOpenOption.WRITE)) {
                output.write(jpeg);
            }
            answer(file.getPath());
        } catch (IOException error) {
            Log.w(TAG, "cannot save the photo", error);
            answer(null);
        }
    }

    private void answer(String path) {
        Consumer<String> waiting = onTaken;
        onTaken = null;
        if (waiting != null) {
            waiting.accept(path);
        }
    }

    private final class DeviceListener extends CameraDevice.StateCallback {
        @Override
        public void onOpened(CameraDevice opened) {
            if (!isWanted || preview == null || !preview.isValid()) {
                opened.close();
                return;
            }
            device = opened;
            startCapture();
        }

        @Override
        public void onDisconnected(CameraDevice lost) {
            lost.close();
            device = null;
            capture = null;
        }

        @Override
        public void onError(CameraDevice broken, int error) {
            Log.w(TAG, "the camera failed with " + error);
            onDisconnected(broken);
        }
    }

    private final class CaptureListener extends CameraCaptureSession.StateCallback {
        @Override
        public void onConfigured(CameraCaptureSession configured) {
            if (device != null) {
                capture = configured;
                startPreview();
            }
        }

        @Override
        public void onConfigureFailed(CameraCaptureSession failed) {
            Log.w(TAG, "the camera refused the preview");
        }
    }
}
