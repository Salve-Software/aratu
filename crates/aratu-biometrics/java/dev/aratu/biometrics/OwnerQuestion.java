package dev.aratu.biometrics;

import android.app.Activity;
import android.content.Context;
import android.content.pm.PackageManager;
import android.hardware.biometrics.BiometricManager;
import android.hardware.biometrics.BiometricManager.Authenticators;
import android.hardware.biometrics.BiometricPrompt;
import android.os.CancellationSignal;

import java.util.function.Consumer;

/** Asks for the face, the finger or the code of the phone, in the dialog of the system. */
final class OwnerQuestion extends BiometricPrompt.AuthenticationCallback {
    private static final int FACE_OR_FINGER = Authenticators.BIOMETRIC_WEAK;
    private static final int CODE = Authenticators.DEVICE_CREDENTIAL;

    private final Consumer<String> onAnswer;

    private OwnerQuestion(Consumer<String> onAnswer) {
        this.onAnswer = onAnswer;
    }

    static String method(Context context) {
        if (!canAsk(context, FACE_OR_FINGER)) {
            return canAsk(context, CODE) ? "code" : null;
        }
        PackageManager phone = context.getPackageManager();
        boolean knowsFaces = phone.hasSystemFeature(PackageManager.FEATURE_FACE);
        boolean knowsFingers = phone.hasSystemFeature(PackageManager.FEATURE_FINGERPRINT);
        if (knowsFaces == knowsFingers) {
            return "face or finger";
        }
        return knowsFaces ? "face" : "finger";
    }

    private static boolean canAsk(Context context, int authenticators) {
        BiometricManager manager = context.getSystemService(BiometricManager.class);
        return manager.canAuthenticate(authenticators) == BiometricManager.BIOMETRIC_SUCCESS;
    }

    // The answer is null for the owner, or else what went wrong.
    static void ask(Activity activity, String reason, boolean doesCodeCount,
            CancellationSignal cancellation, Consumer<String> onAnswer) {
        BiometricPrompt.Builder dialog = new BiometricPrompt.Builder(activity).setTitle(reason);
        if (doesCodeCount) {
            dialog.setAllowedAuthenticators(FACE_OR_FINGER | CODE);
        } else {
            dialog.setAllowedAuthenticators(FACE_OR_FINGER);
            dialog.setNegativeButton(activity.getText(android.R.string.cancel),
                    activity.getMainExecutor(), (shown, button) -> onAnswer.accept("canceled"));
        }
        dialog.build().authenticate(
                cancellation, activity.getMainExecutor(), new OwnerQuestion(onAnswer));
    }

    @Override
    public void onAuthenticationSucceeded(BiometricPrompt.AuthenticationResult result) {
        onAnswer.accept(null);
    }

    @Override
    public void onAuthenticationError(int error, CharSequence message) {
        onAnswer.accept(nameOf(error));
    }

    private static String nameOf(int error) {
        switch (error) {
            case BiometricPrompt.BIOMETRIC_ERROR_CANCELED:
            case BiometricPrompt.BIOMETRIC_ERROR_TIMEOUT:
            case BiometricPrompt.BIOMETRIC_ERROR_USER_CANCELED:
                return "canceled";
            case BiometricPrompt.BIOMETRIC_ERROR_HW_NOT_PRESENT:
            case BiometricPrompt.BIOMETRIC_ERROR_NO_BIOMETRICS:
            case BiometricPrompt.BIOMETRIC_ERROR_NO_DEVICE_CREDENTIAL:
                return "not set up";
            default:
                return "failed";
        }
    }
}
