package dev.aratu.transfers;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

import dev.aratu.AratuApplication;

/** Stops the transfers of a notification, which go on from there when the app starts them again. */
public final class TransferStop extends BroadcastReceiver {
    static final String TERMS = "terms";

    @Override
    public void onReceive(Context context, Intent intent) {
        PendingResult result = goAsync();
        new Thread(() -> {
            Context app = context.getApplicationContext();
            AratuApplication.load(app);
            TransferJob.stop(app, intent.getIntExtra(TERMS, 0));
            result.finish();
        }, "aratu-transfer-stop").start();
    }
}
