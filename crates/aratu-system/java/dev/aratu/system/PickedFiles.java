package dev.aratu.system;

import android.content.ClipData;
import android.content.Intent;
import android.net.Uri;

import java.util.ArrayList;
import java.util.List;

/** What the user picked in a screen of the system, which tells one file and several in other ways. */
final class PickedFiles {
    private PickedFiles() {}

    static List<Uri> of(Intent result) {
        List<Uri> files = new ArrayList<>();
        ClipData clip = result == null ? null : result.getClipData();
        if (clip != null) {
            for (int at = 0; at < clip.getItemCount(); at++) {
                files.add(clip.getItemAt(at).getUri());
            }
        } else if (result != null && result.getData() != null) {
            files.add(result.getData());
        }
        return files;
    }
}
