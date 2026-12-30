package dev.aratu.camera;

import android.Manifest;
import android.app.Activity;
import android.content.ClipData;
import android.content.Intent;
import android.net.Uri;
import android.provider.MediaStore;

import dev.aratu.AratuDelegate;
import dev.aratu.KeptAsk;
import dev.aratu.system.SharedFiles;

import java.io.File;
import java.util.function.Consumer;

/** Takes photos with the camera app. */
final class SystemCamera {
    private SystemCamera() {}

    static void takePhoto(Activity activity, KeptAsk ask, Consumer<String> onTaken) {
        String[] permissions = {Manifest.permission.CAMERA};
        AratuDelegate.of(activity).requestPermissions(permissions, isAllowed -> {
            if (isAllowed) {
                openApp(activity, ask, onTaken);
            } else {
                onTaken.accept(null);
            }
        });
    }

    private static void openApp(Activity activity, KeptAsk ask, Consumer<String> onTaken) {
        File directory = new File(activity.getCacheDir(), "photos");
        directory.mkdirs();
        File photo = new File(directory, System.currentTimeMillis() + ".jpg");
        Uri uri = SharedFiles.uriOf(activity, photo);
        Intent intent = new Intent(MediaStore.ACTION_IMAGE_CAPTURE);
        intent.putExtra(MediaStore.EXTRA_OUTPUT, uri);
        intent.setClipData(ClipData.newRawUri(null, uri));
        intent.addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                | Intent.FLAG_GRANT_READ_URI_PERMISSION);
        AratuDelegate.of(activity).startForResult(intent, ask, photo.getPath(), null,
                (result, path) -> onTaken.accept(new File(path).length() > 0 ? path : null));
    }
}
