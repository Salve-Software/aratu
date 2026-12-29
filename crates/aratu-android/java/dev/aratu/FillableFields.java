package dev.aratu;

import android.content.Context;
import android.graphics.Rect;
import android.util.SparseArray;
import android.view.View;
import android.view.ViewStructure;
import android.view.autofill.AutofillManager;
import android.view.autofill.AutofillValue;

/**
 * The fields of the app that an autofill service knows as children of the editor: it fills them in, and
 * offers to save what is in them once they are done.
 */
final class FillableFields {
    static final int NONE = 0;

    private static final int NUMBERS = 7;
    private static final int TEXTS = 2;
    private static final long STILL_MILLIS = 100;

    private final View editor;
    private final Native app;
    private final Runnable tellPlace = this::tellPlace;
    private Field[] fields = {};
    private int entered = NONE;

    FillableFields(View editor, Native app) {
        this.editor = editor;
        this.app = app;
    }

    void show(int[] numbers, String[] texts) {
        Field[] before = fields;
        fields = new Field[numbers.length / NUMBERS];
        for (int index = 0; index < fields.length; index++) {
            fields[index] = new Field(index, numbers, texts);
        }
        editor.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_YES_EXCLUDE_DESCENDANTS);
        AutofillManager service = service();
        if (service == null) {
            return;
        }
        for (Field field : before) {
            if (find(fields, field.number) == null) {
                service.notifyViewVisibilityChanged(editor, field.number, false);
            }
        }
        for (Field field : fields) {
            Field earlier = find(before, field.number);
            if (earlier == null) {
                service.notifyViewVisibilityChanged(editor, field.number, true);
            } else if (!earlier.text.equals(field.text)) {
                service.notifyValueChanged(editor, field.number, field.value());
            }
        }
    }

    // What the service shows at the field moves once the field is still.
    void move(int number, Rect place) {
        Field field = find(fields, number);
        if (field != null) {
            field.place.set(place);
            editor.removeCallbacks(tellPlace);
            editor.postDelayed(tellPlace, STILL_MILLIS);
        }
    }

    private void tellPlace() {
        Field field = find(fields, entered);
        AutofillManager service = service();
        if (service != null && field != null) {
            service.notifyViewEntered(editor, entered, onScreen(field));
        }
    }

    void save() {
        AutofillManager service = service();
        if (service != null) {
            service.commit();
        }
        entered = NONE;
    }

    void enter(int number) {
        AutofillManager service = number == entered ? null : service();
        if (service != null && entered != NONE) {
            service.notifyViewExited(editor, entered);
        }
        entered = number;
        if (service != null) {
            tellPlace();
        }
    }

    boolean canBeAsked() {
        AutofillManager service = entered == NONE ? null : service();
        return service != null && service.isEnabled();
    }

    void ask() {
        Field field = find(fields, entered);
        AutofillManager service = service();
        if (service != null && field != null) {
            service.requestAutofill(editor, entered, onScreen(field));
        }
    }

    boolean isShown(int number) {
        return find(fields, number) != null;
    }

    void describe(ViewStructure structure) {
        int first = structure.addChildCount(fields.length);
        for (int index = 0; index < fields.length; index++) {
            Field field = fields[index];
            ViewStructure child = structure.newChild(first + index);
            Rect place = field.place;
            child.setAutofillId(structure.getAutofillId(), field.number);
            child.setId(field.number, editor.getContext().getPackageName(), null, null);
            child.setClassName("android.widget.EditText");
            child.setDimens(place.left, place.top, 0, 0, place.width(), place.height());
            child.setVisibility(View.VISIBLE);
            child.setEnabled(field.isEnabled);
            child.setFocusable(true);
            child.setFocused(field.number == entered);
            child.setInputType(field.inputType);
            child.setAutofillType(View.AUTOFILL_TYPE_TEXT);
            child.setAutofillHints(field.hints);
            child.setAutofillValue(field.value());
            child.setDataIsSensitive(true);
        }
    }

    void fill(SparseArray<AutofillValue> values) {
        for (int index = 0; index < values.size(); index++) {
            AutofillValue value = values.valueAt(index);
            if (value.isText()) {
                app.fieldFilled(values.keyAt(index), value.getTextValue().toString());
            }
        }
    }

    private Rect onScreen(Field field) {
        int[] origin = new int[2];
        editor.getRootView().getLocationOnScreen(origin);
        Rect place = new Rect(field.place);
        place.offset(origin[0], origin[1]);
        return place;
    }

    private AutofillManager service() {
        Context activity = editor.getContext();
        return activity.getSystemService(AutofillManager.class);
    }

    private static Field find(Field[] fields, int number) {
        for (Field field : fields) {
            if (field.number == number) {
                return field;
            }
        }
        return null;
    }

    private static final class Field {
        final int number;
        final int inputType;
        final boolean isEnabled;
        final Rect place;
        final String[] hints;
        final String text;

        Field(int index, int[] numbers, String[] texts) {
            int at = index * NUMBERS;
            number = numbers[at];
            inputType = numbers[at + 1];
            isEnabled = numbers[at + 2] != 0;
            place = new Rect(numbers[at + 3], numbers[at + 4], numbers[at + 5], numbers[at + 6]);
            hints = texts[index * TEXTS].split(" ");
            text = texts[index * TEXTS + 1];
        }

        AutofillValue value() {
            return AutofillValue.forText(text);
        }
    }
}
