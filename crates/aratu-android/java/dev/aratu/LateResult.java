package dev.aratu;

import android.app.Activity;
import android.content.Intent;

/**
 * Takes the result of an activity when the system has ended the process that asked for it. The class is
 * public, and has a constructor without arguments. It gets the argument that was given with it, and a
 * result that is null if the activity was cancelled. See {@link AratuDelegate#startForResult}.
 */
public interface LateResult {
    void take(Activity activity, String argument, Intent result);
}
