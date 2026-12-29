package dev.aratu.notesscreen;

import android.app.Activity;
import android.content.Intent;

import com.facebook.react.bridge.BaseActivityEventListener;
import com.facebook.react.bridge.Promise;
import com.facebook.react.bridge.ReactApplicationContext;
import com.facebook.react.bridge.ReadableMap;

import dev.aratu.AratuActivity;

/** Opens the notes for JavaScript. */
public final class NotesScreenModule extends NativeNotesScreenSpec {
    static final String NAME = "NotesScreen";
    private static final int REQUEST = 4_711;

    private Promise waiting;

    NotesScreenModule(ReactApplicationContext context) {
        super(context);
        context.addActivityEventListener(new BaseActivityEventListener() {
            @Override
            public void onActivityResult(Activity activity, int request, int result, Intent data) {
                if (request == REQUEST && waiting != null) {
                    waiting.resolve(AratuActivity.answerOf(data));
                    waiting = null;
                }
            }
        });
    }

    @Override
    public String getName() {
        return NAME;
    }

    @Override
    public void open(ReadableMap value, Promise promise) {
        ReactApplicationContext context = getReactApplicationContext();
        if (!AratuActivity.isSupported(context)) {
            promise.reject("unsupported", "The notes are for Android 11 and later, on 64 bits.");
            return;
        }
        waiting = promise;
        Intent notes = AratuActivity.intent(context, value.toHashMap());
        context.startActivityForResult(notes, REQUEST, null);
    }
}
