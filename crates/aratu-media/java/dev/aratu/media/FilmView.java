package dev.aratu.media;

import android.content.Context;
import android.os.Build;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;

/**
 * Where the film of a player is shown. The decoder fills its surface, which goes to the compositor as it
 * is: nothing of the app draws the frames of a film.
 */
final class FilmView extends SurfaceView implements SurfaceHolder.Callback {
    private final SystemPlayer player;
    private Surface surface;

    FilmView(Context activity, SystemPlayer player) {
        super(activity);
        this.player = player;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            setSurfaceLifecycle(SURFACE_LIFECYCLE_FOLLOWS_ATTACHMENT);
        }
        getHolder().addCallback(this);
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        surface = holder.getSurface();
        player.addSurface(surface);
    }

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {}

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        player.removeSurface(surface);
        surface = null;
    }
}
