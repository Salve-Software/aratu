package dev.aratu;

import android.os.Parcel;
import android.view.Surface;

/** A handle of its own on a surface, which can be let go of while the surface goes on. */
final class SurfaceCopy {
    private SurfaceCopy() {}

    static Surface of(Surface surface) {
        Parcel parcel = Parcel.obtain();
        try {
            surface.writeToParcel(parcel, 0);
            parcel.setDataPosition(0);
            return Surface.CREATOR.createFromParcel(parcel);
        } finally {
            parcel.recycle();
        }
    }
}
