package dev.aratu.system;

import android.app.Activity;
import android.content.ClipData;
import android.content.ContentResolver;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;
import android.os.ext.SdkExtensions;
import android.provider.MediaStore;
import android.util.Log;
import android.webkit.MimeTypeMap;

import dev.aratu.AratuDelegate;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Consumer;

/** Lets the user choose photos, and copies them to the cache directory. */
final class PhotoPicker {
    private static final int EXTENSION_WITH_PICKER = 2;

    private PhotoPicker() {}

    static void pick(Activity activity, int limit, Consumer<String[]> onPicked) {
        AratuDelegate.of(activity).startForResult(intentFor(limit), result -> {
            List<Uri> photos = photosOf(result, limit);
            Runnable copy = () -> onPicked.accept(copyAll(activity, photos));
            new Thread(copy, "aratu-photos").start();
        });
    }

    private static Intent intentFor(int limit) {
        if (hasSystemPicker()) {
            Intent intent = new Intent(MediaStore.ACTION_PICK_IMAGES).setType("image/*");
            int most = Math.min(limit, MediaStore.getPickImagesMaxLimit());
            return most > 1 ? intent.putExtra(MediaStore.EXTRA_PICK_IMAGES_MAX, most) : intent;
        }
        return new Intent(Intent.ACTION_OPEN_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .setType("image/*")
                .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, limit > 1);
    }

    private static boolean hasSystemPicker() {
        return Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU
                || SdkExtensions.getExtensionVersion(Build.VERSION_CODES.R)
                        >= EXTENSION_WITH_PICKER;
    }

    private static List<Uri> photosOf(Intent result, int limit) {
        List<Uri> photos = new ArrayList<>();
        ClipData clip = result == null ? null : result.getClipData();
        if (clip != null) {
            for (int at = 0; at < Math.min(clip.getItemCount(), limit); at++) {
                photos.add(clip.getItemAt(at).getUri());
            }
        } else if (result != null && result.getData() != null) {
            photos.add(result.getData());
        }
        return photos;
    }

    private static String[] copyAll(Activity activity, List<Uri> photos) {
        File directory = new File(activity.getCacheDir(), "photos");
        directory.mkdirs();
        List<String> copies = new ArrayList<>();
        for (Uri photo : photos) {
            File copy = new File(directory, nameFor(activity, photo, copies.size()));
            try (InputStream content = activity.getContentResolver().openInputStream(photo)) {
                Files.copy(content, copy.toPath());
                copies.add(copy.getPath());
            } catch (IOException | SecurityException error) {
                Log.w("Aratu", "cannot copy " + photo, error);
            }
        }
        return copies.toArray(new String[0]);
    }

    private static String nameFor(Activity activity, Uri photo, int index) {
        ContentResolver resolver = activity.getContentResolver();
        String extension = MimeTypeMap.getSingleton()
                .getExtensionFromMimeType(resolver.getType(photo));
        String name = System.currentTimeMillis() + "-" + index;
        return extension == null ? name : name + "." + extension;
    }
}
