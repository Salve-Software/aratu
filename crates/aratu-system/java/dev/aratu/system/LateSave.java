package dev.aratu.system;

import android.app.Activity;
import android.content.Intent;

import dev.aratu.LateResult;

/** Writes a file that the user keeps, if the app ended while they chose the place. It is empty until then. */
public final class LateSave implements LateResult {
    @Override
    public void take(Activity activity, String path, Intent result) {
        Documents.write(activity, path, result, place -> {});
    }
}
