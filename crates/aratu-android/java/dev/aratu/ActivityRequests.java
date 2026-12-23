package dev.aratu;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.util.SparseArray;

import java.util.Arrays;
import java.util.function.Consumer;

/** The activities and permission dialogs whose answers are awaited. */
final class ActivityRequests {
    private final Activity activity;
    private final SparseArray<Consumer<Intent>> results = new SparseArray<>();
    private final SparseArray<Consumer<Boolean>> permissions = new SparseArray<>();
    private int lastCode;

    ActivityRequests(Activity activity) {
        this.activity = activity;
    }

    void startForResult(Intent intent, Consumer<Intent> onResult) {
        int code = ++lastCode;
        results.put(code, onResult);
        try {
            activity.startActivityForResult(intent, code);
        } catch (ActivityNotFoundException missing) {
            finish(code, Activity.RESULT_CANCELED, null);
        }
    }

    void finish(int code, int result, Intent data) {
        Consumer<Intent> onResult = results.get(code);
        results.remove(code);
        if (onResult != null) {
            onResult.accept(result == Activity.RESULT_OK ? data : null);
        }
    }

    void requestPermissions(String[] names, Consumer<Boolean> onAnswer) {
        if (Arrays.stream(names).allMatch(this::isGranted)) {
            onAnswer.accept(true);
            return;
        }
        int code = ++lastCode;
        permissions.put(code, onAnswer);
        activity.requestPermissions(names, code);
    }

    void answerPermissions(int code, int[] answers) {
        Consumer<Boolean> onAnswer = permissions.get(code);
        permissions.remove(code);
        if (onAnswer != null) {
            onAnswer.accept(answers.length > 0 && Arrays.stream(answers)
                    .allMatch(answer -> answer == PackageManager.PERMISSION_GRANTED));
        }
    }

    private boolean isGranted(String name) {
        return activity.checkSelfPermission(name) == PackageManager.PERMISSION_GRANTED;
    }
}
