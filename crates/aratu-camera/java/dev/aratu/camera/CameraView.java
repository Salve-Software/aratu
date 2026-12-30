package dev.aratu.camera;

import android.app.Activity;
import android.view.Gravity;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.widget.FrameLayout;

import java.util.function.Consumer;

/** The live preview of a camera, which is open while the view is on the screen. */
final class CameraView extends FrameLayout implements SurfaceHolder.Callback {
    private final Activity activity;
    private final SurfaceView preview;
    private CameraSession session;
    private boolean isFront;
    private boolean isTorchOn;
    private long watch;
    private Surface surface;

    CameraView(Activity activity, boolean isFront) {
        super(activity);
        this.activity = activity;
        this.isFront = isFront;
        preview = new SurfaceView(activity);
        preview.getHolder().addCallback(this);
        addView(preview, new LayoutParams(1, 1, Gravity.CENTER));
        session = createSession();
    }

    private CameraSession createSession() {
        CameraSession created = CameraSession.find(activity, isFront);
        if (created != null) {
            preview.getHolder().setFixedSize(
                    created.previewSize.getWidth(), created.previewSize.getHeight());
            created.setWatch(watch);
        }
        return created;
    }

    // The preview covers the view: what does not fit is cut by the bounds of the window.
    @Override
    protected void onMeasure(int widthSpec, int heightSpec) {
        int width = MeasureSpec.getSize(widthSpec);
        int height = MeasureSpec.getSize(heightSpec);
        float aspect = session == null ? 1 : session.aspectOnDisplay(getDisplay());
        int coverWidth = Math.max(width, Math.round(height * aspect));
        int coverHeight = Math.max(height, Math.round(width / aspect));
        preview.measure(MeasureSpec.makeMeasureSpec(coverWidth, MeasureSpec.EXACTLY),
                MeasureSpec.makeMeasureSpec(coverHeight, MeasureSpec.EXACTLY));
        setMeasuredDimension(width, height);
    }

    @Override
    protected void onLayout(boolean changed, int left, int top, int right, int bottom) {
        int x = (right - left - preview.getMeasuredWidth()) / 2;
        int y = (bottom - top - preview.getMeasuredHeight()) / 2;
        preview.layout(x, y, x + preview.getMeasuredWidth(), y + preview.getMeasuredHeight());
    }

    void setFront(boolean front) {
        if (front == isFront) {
            return;
        }
        isFront = front;
        close();
        session = createSession();
        requestLayout();
        openIfReady();
    }

    void setTorch(boolean isOn) {
        isTorchOn = isOn;
        if (session != null) {
            session.setTorch(isOn);
        }
    }

    void setWatch(long number) {
        watch = number;
        if (session != null) {
            session.setWatch(number);
        }
    }

    void takePhoto(Consumer<String> onTaken) {
        if (session == null) {
            onTaken.accept(null);
        } else {
            session.takePhoto(getDisplay(), onTaken);
        }
    }

    private void openIfReady() {
        if (session != null && surface != null) {
            session.open(surface, isTorchOn);
        }
    }

    private void close() {
        if (session != null) {
            session.close();
        }
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {}

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        surface = holder.getSurface();
        openIfReady();
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        surface = null;
        close();
    }
}
