package dev.aratu.system;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import android.webkit.MimeTypeMap;

import java.io.File;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.util.Locale;

/** Lets another app use the files that an intent gives it, for reading or for writing. */
public final class SharedFiles extends ContentProvider {
    private static final String DATA = "data";
    private static final String CACHE = "cache";

    public static Uri uriOf(Context context, File file) {
        String path = canonicalPathOf(file);
        String kind = path.startsWith(root(context, CACHE)) ? CACHE : DATA;
        String root = root(context, kind);
        if (!path.startsWith(root)) {
            throw new IllegalArgumentException(file + " is not in the directories of the app");
        }
        return new Uri.Builder().scheme("content").authority(context.getPackageName() + ".shared")
                .appendPath(kind).appendEncodedPath(Uri.encode(path.substring(root.length()), "/"))
                .build();
    }

    static String typeOf(String path) {
        String extension = path.substring(path.lastIndexOf('.') + 1).toLowerCase(Locale.ROOT);
        String type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension);
        return type == null ? "application/octet-stream" : type;
    }

    private static String root(Context context, String kind) {
        File directory = kind.equals(CACHE) ? context.getCacheDir() : context.getFilesDir();
        return canonicalPathOf(directory) + "/";
    }

    private static String canonicalPathOf(File file) {
        try {
            return file.getCanonicalPath();
        } catch (IOException error) {
            throw new IllegalArgumentException(file.toString(), error);
        }
    }

    private File fileOf(Uri uri) {
        String kind = uri.getPathSegments().get(0);
        String root = root(getContext(), kind);
        File file = new File(root, uri.getPath().substring(kind.length() + 2));
        if (!canonicalPathOf(file).startsWith(root)) {
            throw new SecurityException(uri.toString());
        }
        return file;
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        return ParcelFileDescriptor.open(fileOf(uri), ParcelFileDescriptor.parseMode(mode));
    }

    @Override
    public String getType(Uri uri) {
        return typeOf(uri.getPath());
    }

    @Override
    public Cursor query(Uri uri, String[] columns, String selection, String[] arguments,
            String order) {
        File file = fileOf(uri);
        MatrixCursor cursor = new MatrixCursor(
                new String[] {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE}, 1);
        cursor.addRow(new Object[] {file.getName(), file.length()});
        return cursor;
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] arguments) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int delete(Uri uri, String selection, String[] arguments) {
        throw new UnsupportedOperationException();
    }
}
