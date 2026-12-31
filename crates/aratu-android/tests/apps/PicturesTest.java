package dev.aratu.tests;

import android.content.ClipData;
import android.content.ClipboardManager;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.net.Uri;
import android.os.Build;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;

import java.io.IOException;
import java.io.InputStream;

/** Takes the ticket of the `services` example out of it, and looks at it as another app does. */
public final class PicturesTest extends ServicesTest {
    private static final String PHOTOS = "content://media/external/images/media";
    private static final String READ_CLIPBOARD =
            "android.permission.READ_CLIPBOARD_IN_BACKGROUND";
    private static final int POINTS_WIDE = 320;

    @Override
    protected void runTests() {
        openApp();
        copy();
        openApp();
        pasteAsText();
        save();
        share();
    }

    private void copy() {
        open("Copy a ticket");
        waitFor("word of it", () -> findText("Copied"));
        ui.adoptShellPermissionIdentity(READ_CLIPBOARD);
        try {
            ClipData clip = getContext().getSystemService(ClipboardManager.class).getPrimaryClip();
            checkEquals("what is on the clipboard", "image/png",
                    clip.getDescription().getMimeType(0));
            check("it has the pixels of the phone",
                    widthOf(clip.getItemAt(0).getUri()) == toPixels(POINTS_WIDE));
        } finally {
            ui.dropShellPermissionIdentity();
        }
    }

    private void pasteAsText() {
        open("Paste");
        waitFor("no text", () -> findText("Nothing to paste"));
        check("a picture is no text", true);
    }

    private int widthOf(Uri picture) {
        try (InputStream content = getContext().getContentResolver().openInputStream(picture)) {
            Bitmap ticket = BitmapFactory.decodeStream(content);
            return ticket.getWidth();
        } catch (IOException unread) {
            throw new AssertionError("no picture at " + picture, unread);
        }
    }

    private void save() {
        open("Save a ticket");
        waitFor("word of it", () -> findText("Among your photos"));
        String where = " --where owner_package_name='" + app + "'";
        boolean isMeasured = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S;
        String photos = shell("content query --uri " + PHOTOS + " --projection relative_path:"
                + (isMeasured ? "width:" : "") + "_display_name" + where);
        shell("content delete --uri " + PHOTOS + where);
        String width = isMeasured ? "width=" + toPixels(POINTS_WIDE) + ", " : "";
        checkEquals("the photos of the user", "Row: 0 relative_path=Pictures/Aratu Services/, "
                + width + "_display_name=Ticket.png", photos.trim());
    }

    private void share() {
        open("Share a ticket");
        waitFor("the apps to share it with", () -> isInFront() ? null : ui.getRootInActiveWindow());
        press(KeyEvent.KEYCODE_BACK);
        AccessibilityNodeInfo row = reveal("Share a ticket");
        check("the user is back in the app", row != null);
    }
}
