package dev.aratu.tests;

import android.app.assist.AssistStructure;
import android.os.CancellationSignal;
import android.service.autofill.AutofillService;
import android.service.autofill.Dataset;
import android.service.autofill.FillCallback;
import android.service.autofill.FillContext;
import android.service.autofill.FillRequest;
import android.service.autofill.FillResponse;
import android.service.autofill.SaveCallback;
import android.service.autofill.SaveInfo;
import android.service.autofill.SaveRequest;
import android.view.autofill.AutofillId;
import android.view.autofill.AutofillValue;
import android.widget.RemoteViews;

import java.util.ArrayList;
import java.util.List;

/** A password manager for `PasswordsTest`, which knows one account and forgets what it is to save. */
public final class PasswordKeeper extends AutofillService {
    static final String ACCOUNT = "The account of Ana";
    static final String NAME = "ana@example.com";
    static final String PASSWORD = "tide-Harbor-29";

    static volatile String asked = "";
    static volatile String saved = "";

    @Override
    public void onFillRequest(
            FillRequest request, CancellationSignal cancel, FillCallback callback) {
        List<AssistStructure.ViewNode> fields = fieldsOf(request.getFillContexts());
        StringBuilder hints = new StringBuilder();
        RemoteViews shown = new RemoteViews(getPackageName(), android.R.layout.simple_list_item_1);
        shown.setTextViewText(android.R.id.text1, ACCOUNT);
        Dataset.Builder account = new Dataset.Builder(shown);
        AutofillId[] ids = new AutofillId[fields.size()];
        for (int index = 0; index < ids.length; index++) {
            AssistStructure.ViewNode field = fields.get(index);
            String first = field.getAutofillHints()[0];
            hints.append(String.join(" ", field.getAutofillHints())).append(';');
            ids[index] = field.getAutofillId();
            String known = first.equals("password") ? PASSWORD : NAME;
            account.setValue(ids[index], AutofillValue.forText(known));
        }
        asked = hints.toString();
        int kinds = SaveInfo.SAVE_DATA_TYPE_USERNAME | SaveInfo.SAVE_DATA_TYPE_PASSWORD;
        callback.onSuccess(new FillResponse.Builder()
                .addDataset(account.build())
                .setSaveInfo(new SaveInfo.Builder(kinds, ids).build())
                .build());
    }

    @Override
    public void onSaveRequest(SaveRequest request, SaveCallback callback) {
        StringBuilder texts = new StringBuilder();
        for (AssistStructure.ViewNode field : fieldsOf(request.getFillContexts())) {
            texts.append(field.getAutofillValue().getTextValue()).append(';');
        }
        saved = texts.toString();
        callback.onSuccess();
    }

    private static List<AssistStructure.ViewNode> fieldsOf(List<FillContext> contexts) {
        AssistStructure structure = contexts.get(contexts.size() - 1).getStructure();
        List<AssistStructure.ViewNode> found = new ArrayList<>();
        for (int index = 0; index < structure.getWindowNodeCount(); index++) {
            collect(structure.getWindowNodeAt(index).getRootViewNode(), found);
        }
        return found;
    }

    private static void collect(
            AssistStructure.ViewNode node, List<AssistStructure.ViewNode> found) {
        if (node.getAutofillHints() != null) {
            found.add(node);
        }
        for (int index = 0; index < node.getChildCount(); index++) {
            collect(node.getChildAt(index), found);
        }
    }
}
