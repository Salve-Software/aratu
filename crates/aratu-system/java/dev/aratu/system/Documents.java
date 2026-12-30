package dev.aratu.system;

import android.app.Activity;
import android.content.ContentResolver;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;
import android.util.Log;

import dev.aratu.AratuDelegate;
import dev.aratu.KeptAsk;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.function.Consumer;

/**
 * The screens of the system in which the user picks files for the app, and keeps those of the app. What is
 * picked is copied, each file to a folder of its own. The other one tells the place once the file is there.
 */
final class Documents {
    private static final String ANY_NAME = "file";

    private Documents() {}

    static void pick(Activity activity, String[] kinds, boolean areSeveral, String folder,
            KeptAsk ask, Consumer<String[]> onPicked) {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .setType("*/*")
                .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, areSeveral);
        if (kinds.length > 0) {
            String[] types = Arrays.stream(kinds).map(Documents::typeOf).toArray(String[]::new);
            intent.putExtra(Intent.EXTRA_MIME_TYPES, types);
        }
        AratuDelegate.of(activity).startForResult(intent, ask, null, null, (result, note) -> {
            List<Uri> files = PickedFiles.of(result);
            inBackground(() -> onPicked.accept(
                    copyAll(activity.getContentResolver(), files, new File(folder))));
        });
    }

    private static String typeOf(String kind) {
        return kind.contains("/") ? kind : SharedFiles.typeOf(kind);
    }

    private static String[] copyAll(ContentResolver resolver, List<Uri> files, File folder) {
        List<String> copies = new ArrayList<>();
        for (Uri file : files) {
            String own = System.currentTimeMillis() + "-" + copies.size();
            File copy = new File(new File(folder, own), nameOf(resolver, file));
            copy.getParentFile().mkdirs();
            try (InputStream content = resolver.openInputStream(file)) {
                Files.copy(content, copy.toPath());
                copies.add(copy.getPath());
            } catch (IOException | RuntimeException refused) {
                Log.w("Aratu", "cannot copy " + file, refused);
            }
        }
        return copies.toArray(new String[0]);
    }

    // Another app gives the name, which must not lead out of the folder.
    private static String nameOf(ContentResolver resolver, Uri file) {
        String name = null;
        String[] columns = {OpenableColumns.DISPLAY_NAME};
        try (Cursor cursor = resolver.query(file, columns, null, null, null)) {
            if (cursor != null && cursor.moveToFirst()) {
                name = cursor.getString(0);
            }
        } catch (RuntimeException refused) {
            Log.w("Aratu", "no name for " + file, refused);
        }
        String own = name == null ? "" : new File(name.replace('\0', ' ')).getName();
        return own.isEmpty() || own.equals("..") || own.equals(".") ? ANY_NAME : own;
    }

    static void save(Activity activity, String path, KeptAsk ask, Consumer<Uri> onSaved) {
        Intent intent = new Intent(Intent.ACTION_CREATE_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .setType(SharedFiles.typeOf(path))
                .putExtra(Intent.EXTRA_TITLE, new File(path).getName());
        AratuDelegate.of(activity).startForResult(intent, ask, path, LateSave.class,
                (result, saved) -> write(activity, saved, result, onSaved));
    }

    static void write(
            Activity activity, String path, Intent result, Consumer<Uri> onSaved) {
        Uri place = result == null ? null : result.getData();
        ContentResolver resolver = activity.getContentResolver();
        inBackground(() -> onSaved.accept(
                place != null && write(resolver, new File(path), place) ? place : null));
    }

    private static boolean write(ContentResolver resolver, File file, Uri place) {
        try (OutputStream content = resolver.openOutputStream(place, "wt")) {
            Files.copy(file.toPath(), content);
            return true;
        } catch (IOException | RuntimeException refused) {
            Log.w("Aratu", "cannot write " + place, refused);
            return false;
        }
    }

    static void inBackground(Runnable work) {
        new Thread(work, "aratu-files").start();
    }
}
