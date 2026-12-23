package dev.aratu.camera;

import android.Manifest;
import android.content.ClipData;
import android.content.Intent;
import android.net.Uri;
import android.provider.MediaStore;

import dev.aratu.AratuActivity;
import dev.aratu.system.SharedFiles;

import java.io.File;
import java.util.function.Consumer;

/** The permission for the camera, and photos taken with the camera app. */
final class SystemCamera {
    private SystemCamera() {}

    static void requestPermission(AratuActivity activity, Consumer<Boolean> onAnswer) {
        activity.requestPermissions(new String[] {Manifest.permission.CAMERA}, onAnswer);
    }

    static void takePhoto(AratuActivity activity, Consumer<String> onTaken) {
        requestPermission(activity, isAllowed -> {
            if (isAllowed) {
                openApp(activity, onTaken);
            } else {
                onTaken.accept(null);
            }
        });
    }

    private static void openApp(AratuActivity activity, Consumer<String> onTaken) {
        File directory = new File(activity.getCacheDir(), "photos");
        directory.mkdirs();
        File photo = new File(directory, System.currentTimeMillis() + ".jpg");
        Uri uri = SharedFiles.uriOf(activity, photo);
        Intent intent = new Intent(MediaStore.ACTION_IMAGE_CAPTURE);
        intent.putExtra(MediaStore.EXTRA_OUTPUT, uri);
        intent.setClipData(ClipData.newRawUri(null, uri));
        intent.addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                | Intent.FLAG_GRANT_READ_URI_PERMISSION);
        activity.startForResult(intent,
                result -> onTaken.accept(photo.length() > 0 ? photo.getPath() : null));
    }
}
