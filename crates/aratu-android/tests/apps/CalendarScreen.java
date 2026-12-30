package dev.aratu.tests;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.provider.CalendarContract;
import android.provider.CalendarContract.Events;
import android.widget.TextView;

import java.time.Instant;
import java.time.LocalDateTime;
import java.time.ZoneId;

/** A calendar that shows the appointment it is given. That of an emulator asks for an account first. */
public final class CalendarScreen extends Activity {
    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        Intent event = getIntent();
        TextView shown = new TextView(this);
        shown.setText(String.join(", ", event.getStringExtra(Events.TITLE),
                event.getStringExtra(Events.EVENT_LOCATION),
                timeIn(event, CalendarContract.EXTRA_EVENT_BEGIN_TIME),
                timeIn(event, CalendarContract.EXTRA_EVENT_END_TIME)));
        setContentView(shown);
    }

    private static String timeIn(Intent event, String extra) {
        Instant time = Instant.ofEpochMilli(event.getLongExtra(extra, 0));
        return LocalDateTime.ofInstant(time, ZoneId.systemDefault()).toString();
    }
}
