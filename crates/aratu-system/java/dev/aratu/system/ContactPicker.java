package dev.aratu.system;

import android.app.Activity;
import android.content.ContentResolver;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.Build;
import android.provider.ContactsContract.CommonDataKinds.Email;
import android.provider.ContactsContract.CommonDataKinds.Phone;
import android.provider.ContactsContract.Data;
import android.util.Log;

import dev.aratu.AratuDelegate;
import dev.aratu.KeptAsk;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Consumer;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * The screen of the system in which the user chooses contacts. The app gets those alone, and needs no permission:
 * with all their numbers and addresses from Android 17 on, and before it one, with the number that is tapped.
 */
final class ContactPicker {
    private static final int FIRST_WITH_PICKER = 37;
    private static final String PICK = "android.provider.action.PICK_CONTACTS";
    private static final String OF_THE_SYSTEM = "android.intent.extra.USE_SYSTEM_CONTACTS_PICKER";
    private static final String FIELDS =
            "android.provider.extra.PICK_CONTACTS_REQUESTED_DATA_FIELDS";
    private static final String[] COLUMNS = {
        Data.LOOKUP_KEY, Data.DISPLAY_NAME_PRIMARY, Data.MIMETYPE, Data.DATA1
    };

    private ContactPicker() {}

    static void pick(
            Activity activity, boolean areSeveral, KeptAsk ask, Consumer<String> onPicked) {
        Intent intent = intentFor(areSeveral);
        AratuDelegate.of(activity).startForResult(intent, ask, null, null, (result, note) -> {
            Uri picked = result == null ? null : result.getData();
            ContentResolver resolver = activity.getContentResolver();
            Documents.inBackground(
                    () -> onPicked.accept(picked == null ? null : read(resolver, picked)));
        });
    }

    // Without `OF_THE_SYSTEM`, an app that is not made for Android 17 is offered an empty list of apps.
    private static Intent intentFor(boolean areSeveral) {
        if (Build.VERSION.SDK_INT < FIRST_WITH_PICKER) {
            return new Intent(Intent.ACTION_PICK, Phone.CONTENT_URI);
        }
        List<String> fields = List.of(Phone.CONTENT_ITEM_TYPE, Email.CONTENT_ITEM_TYPE);
        return new Intent(PICK)
                .putExtra(OF_THE_SYSTEM, true)
                .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, areSeveral)
                .putStringArrayListExtra(FIELDS, new ArrayList<>(fields));
    }

    // Each row is one number or one address, and those of a person have the same key.
    private static String read(ContentResolver resolver, Uri picked) {
        Map<String, JSONObject> people = new LinkedHashMap<>();
        try (Cursor rows = resolver.query(picked, COLUMNS, null, null, null)) {
            while (rows != null && rows.moveToNext()) {
                JSONObject person = people.get(rows.getString(0));
                if (person == null) {
                    String name = rows.getString(1);
                    person = new JSONObject()
                            .put("name", name == null ? "" : name)
                            .put("phones", new JSONArray())
                            .put("emails", new JSONArray());
                    people.put(rows.getString(0), person);
                }
                boolean isEmail = Email.CONTENT_ITEM_TYPE.equals(rows.getString(2));
                String value = rows.getString(3);
                if (value != null) {
                    person.getJSONArray(isEmail ? "emails" : "phones").put(value);
                }
            }
        } catch (JSONException | RuntimeException refused) {
            Log.w("Aratu", "cannot read " + picked, refused);
        }
        return new JSONArray(people.values()).toString();
    }
}
