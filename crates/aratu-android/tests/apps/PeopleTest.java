package dev.aratu.tests;

import android.Manifest.permission;
import android.content.ContentResolver;
import android.content.ContentUris;
import android.content.ContentValues;
import android.graphics.Rect;
import android.net.Uri;
import android.os.SystemClock;
import android.provider.ContactsContract.CommonDataKinds.Email;
import android.provider.ContactsContract.CommonDataKinds.Phone;
import android.provider.ContactsContract.CommonDataKinds.StructuredName;
import android.provider.ContactsContract.Data;
import android.provider.ContactsContract.RawContacts;

import java.time.LocalDate;

/** Chooses a contact for the `services` example in the screen of the system, and looks at a visit in the calendar. */
public final class PeopleTest extends ServicesTest {
    private static final String NAME = "Dana Reis";
    private static final String PHONE = "+55 48 99999-0001";
    private static final String EMAIL = "dana@example.com";

    @Override
    protected void runTests() {
        Uri person = addPerson();
        try {
            openApp();
            open("Choose a contact");
            for (String step : new String[] {NAME, "Done"}) {
                choose(waitFor(step, () -> overTheApp(node -> textOf(node).equals(step))));
            }
            waitFor("what the app got", () -> findText(NAME + ", " + PHONE + ", " + EMAIL));
            check("the app has what reaches them, and asked for nothing", true);
        } finally {
            withContacts(contacts -> contacts.delete(person, null, null));
        }
        open("Plan a visit");
        LocalDate day = LocalDate.now().plusDays(1);
        String visit = "Visit to the harbor, Pier 3, Florianópolis, " + day + "T09:00, " + day + "T10:00";
        Rect row = boundsOf(waitFor("the calendars",
                () -> overTheApp(node -> textOf(node).equals("A calendar"))));
        SystemClock.sleep(SETTLING_MILLIS);
        tap(row);
        choose(waitFor("a choice", () -> overTheApp(
                node -> textOf(node).equals("Just once") && node.isEnabled())));
        waitFor("the visit in it", () -> overTheApp(node -> textOf(node).equals(visit)));
        check("a calendar has the visit, for the user to keep", true);
    }

    private interface Work {
        void with(ContentResolver contacts);
    }

    private void withContacts(Work work) {
        ui.adoptShellPermissionIdentity(permission.READ_CONTACTS, permission.WRITE_CONTACTS);
        try {
            work.with(getContext().getContentResolver());
        } finally {
            ui.dropShellPermissionIdentity();
        }
    }

    private Uri addPerson() {
        Uri[] person = new Uri[1];
        withContacts(contacts -> {
            person[0] = contacts.insert(RawContacts.CONTENT_URI, new ContentValues());
            add(contacts, person[0], StructuredName.CONTENT_ITEM_TYPE, NAME);
            add(contacts, person[0], Phone.CONTENT_ITEM_TYPE, PHONE);
            add(contacts, person[0], Email.CONTENT_ITEM_TYPE, EMAIL);
        });
        return person[0];
    }

    private static void add(ContentResolver contacts, Uri person, String kind, String value) {
        ContentValues row = new ContentValues();
        row.put(Data.RAW_CONTACT_ID, ContentUris.parseId(person));
        row.put(Data.MIMETYPE, kind);
        row.put(Data.DATA1, value);
        contacts.insert(Data.CONTENT_URI, row);
    }
}
