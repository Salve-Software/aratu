package dev.aratu;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.os.Bundle;
import android.util.Log;
import android.util.SparseArray;

import java.util.ArrayDeque;
import java.util.Arrays;
import java.util.function.Consumer;

/** The activities and permission dialogs whose answers are awaited. */
final class ActivityRequests {
    private static final String REFUSALS = "dev.aratu.refusals";
    private static final String LAST_CODE = "dev.aratu.last_code";
    private static final String TAKERS = "dev.aratu.takers";
    private static final int UNDECIDED = 0;
    private static final int GRANTED = 1;
    private static final int DENIED = 2;
    private static final int FAR_FROM_THE_CODES_OF_AN_ACTIVITY = 0x4152;

    private final Activity activity;
    private final SparseArray<Consumer<Intent>> results = new SparseArray<>();
    private final SparseArray<String[]> lateTakers = new SparseArray<>();
    private final SparseArray<Consumer<Boolean>> permissions = new SparseArray<>();
    private final ArrayDeque<Runnable> nextQuestions = new ArrayDeque<>();
    private int lastCode = FAR_FROM_THE_CODES_OF_AN_ACTIVITY;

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

    void startForResult(Intent intent, Consumer<Intent> onResult,
            Class<? extends LateResult> late, String argument) {
        lateTakers.put(lastCode + 1, new String[] {late.getName(), argument});
        startForResult(intent, onResult);
    }

    void finish(int code, int result, Intent data) {
        Consumer<Intent> onResult = results.get(code);
        String[] taker = lateTakers.get(code);
        results.remove(code);
        lateTakers.remove(code);
        Intent answer = result == Activity.RESULT_OK ? data : null;
        if (onResult != null) {
            onResult.accept(answer);
        } else if (taker != null) {
            giveLate(taker[0], taker[1], answer);
        }
    }

    private void giveLate(String taker, String argument, Intent result) {
        try {
            Object late = Class.forName(taker).getDeclaredConstructor().newInstance();
            ((LateResult) late).take(activity, argument, result);
        } catch (ReflectiveOperationException ofAnotherVersion) {
            Log.w("Aratu", "nobody takes a late result", ofAnotherVersion);
        }
    }

    void save(Bundle state) {
        Bundle named = new Bundle();
        for (int at = 0; at < lateTakers.size(); at++) {
            named.putStringArray(String.valueOf(lateTakers.keyAt(at)), lateTakers.valueAt(at));
        }
        state.putBundle(TAKERS, named);
        state.putInt(LAST_CODE, lastCode);
    }

    void restore(Bundle state) {
        Bundle named = state.getBundle(TAKERS);
        if (named == null) {
            return;
        }
        lastCode = state.getInt(LAST_CODE);
        for (String code : named.keySet()) {
            lateTakers.put(Integer.parseInt(code), named.getStringArray(code));
        }
    }

    // Android refuses a question while it asks another one, as if the user had said no.
    void requestPermissions(String[] names, Consumer<Boolean> onAnswer) {
        if (Arrays.stream(names).allMatch(this::isGranted)) {
            onAnswer.accept(true);
            return;
        }
        if (permissions.size() > 0) {
            nextQuestions.add(() -> requestPermissions(names, onAnswer));
            return;
        }
        int code = ++lastCode;
        permissions.put(code, onAnswer);
        activity.requestPermissions(names, code);
    }

    void answerPermissions(int code, String[] names, int[] answers) {
        rememberRefusals(names);
        Consumer<Boolean> onAnswer = permissions.get(code);
        permissions.remove(code);
        if (onAnswer != null) {
            onAnswer.accept(answers.length > 0 && Arrays.stream(answers)
                    .allMatch(answer -> answer == PackageManager.PERMISSION_GRANTED));
        }
        while (permissions.size() == 0 && !nextQuestions.isEmpty()) {
            nextQuestions.remove().run();
        }
    }

    int permissionState(String[] names) {
        int state = GRANTED;
        for (String name : names) {
            if (isGranted(name)) {
                continue;
            }
            boolean canAsk = activity.shouldShowRequestPermissionRationale(name);
            if (!canAsk && refusals().getBoolean(name, false)) {
                return DENIED;
            }
            state = UNDECIDED;
        }
        return state;
    }

    // A rationale is only due between the first refusal and the last. Without this memory, a
    // permission that was never asked for looks like one that cannot be asked for again.
    private void rememberRefusals(String[] names) {
        for (String name : names) {
            if (activity.shouldShowRequestPermissionRationale(name)) {
                refusals().edit().putBoolean(name, true).apply();
            }
        }
    }

    private SharedPreferences refusals() {
        return activity.getSharedPreferences(REFUSALS, Context.MODE_PRIVATE);
    }

    private boolean isGranted(String name) {
        return activity.checkSelfPermission(name) == PackageManager.PERMISSION_GRANTED;
    }
}
