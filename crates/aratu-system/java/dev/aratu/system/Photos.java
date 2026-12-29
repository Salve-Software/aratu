package dev.aratu.system;

import android.app.Activity;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.net.Uri;
import android.os.Environment;
import android.provider.MediaStore.Images;
import android.provider.MediaStore.MediaColumns;
import android.provider.MediaStore.Video;
import android.util.Log;

import java.io.File;
import java.io.IOException;
import java.io.OutputStream;
import java.nio.file.Files;
import java.util.function.Consumer;

/**
 * Adds a photo or a video of the app to those of the user, in an album with the name of the app, which
 * needs no permission. Tells the place once all of it is there.
 */
final class Photos {
    private Photos() {}

    static void save(Activity activity, String path, Consumer<Uri> onSaved) {
        ContentResolver resolver = activity.getContentResolver();
        CharSequence label = activity.getApplicationInfo().loadLabel(activity.getPackageManager());
        String album = label.toString().replace('/', ' ');
        Documents.inBackground(() -> onSaved.accept(add(resolver, new File(path), album)));
    }

    private static Uri add(ContentResolver resolver, File file, String album) {
        String type = SharedFiles.typeOf(file.getPath());
        boolean isVideo = type.startsWith("video/");
        String folder = isVideo ? Environment.DIRECTORY_MOVIES : Environment.DIRECTORY_PICTURES;
        ContentValues values = new ContentValues();
        values.put(MediaColumns.DISPLAY_NAME, file.getName());
        values.put(MediaColumns.MIME_TYPE, type);
        values.put(MediaColumns.RELATIVE_PATH, folder + "/" + album);
        values.put(MediaColumns.IS_PENDING, 1);
        Uri all = isVideo ? Video.Media.EXTERNAL_CONTENT_URI : Images.Media.EXTERNAL_CONTENT_URI;
        Uri place = null;
        try {
            place = resolver.insert(all, values);
            write(resolver, file, place);
            ContentValues done = new ContentValues();
            done.put(MediaColumns.IS_PENDING, 0);
            resolver.update(place, done, null, null);
            return place;
        } catch (IOException | RuntimeException refused) {
            Log.w("Aratu", "cannot add " + file + " to the photos", refused);
            if (place != null) {
                resolver.delete(place, null, null);
            }
            return null;
        }
    }

    private static void write(ContentResolver resolver, File file, Uri place) throws IOException {
        try (OutputStream content = resolver.openOutputStream(place)) {
            Files.copy(file.toPath(), content);
        }
    }
}
