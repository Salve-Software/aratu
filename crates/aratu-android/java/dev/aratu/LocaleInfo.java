package dev.aratu;

import android.content.Context;
import android.text.format.DateFormat;

import java.time.DayOfWeek;
import java.time.Month;
import java.time.format.TextStyle;
import java.time.temporal.WeekFields;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/** How dates are written in the language and region of the user. */
final class LocaleInfo {
    private LocaleInfo() {}

    static String[] words(Context context) {
        Locale locale = localeOf(context);
        List<String> words = new ArrayList<>();
        words.add(locale.toLanguageTag());
        for (Month month : Month.values()) {
            words.add(month.getDisplayName(TextStyle.FULL_STANDALONE, locale));
        }
        for (DayOfWeek day : DayOfWeek.values()) {
            words.add(day.getDisplayName(TextStyle.SHORT_STANDALONE, locale));
        }
        return words.toArray(new String[0]);
    }

    static int firstWeekday(Context context) {
        return WeekFields.of(localeOf(context)).getFirstDayOfWeek().getValue() - 1;
    }

    static boolean uses24Hours(Context context) {
        return DateFormat.is24HourFormat(context);
    }

    private static Locale localeOf(Context context) {
        return context.getResources().getConfiguration().getLocales().get(0);
    }
}
