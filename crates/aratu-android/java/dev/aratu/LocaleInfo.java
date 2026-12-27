package dev.aratu;

import android.content.Context;
import android.icu.text.DateFormatSymbols;
import android.icu.text.DisplayContext;
import android.icu.text.NumberFormat;
import android.icu.text.RelativeDateTimeFormatter;
import android.icu.text.RelativeDateTimeFormatter.RelativeDateTimeUnit;
import android.icu.util.Currency;
import android.icu.util.GregorianCalendar;
import android.icu.util.ULocale;
import android.text.format.DateFormat;

import java.time.DayOfWeek;
import java.time.Month;
import java.time.format.TextStyle;
import java.time.temporal.WeekFields;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/** How days and numbers are written in the language and region of the user, or in those of a tag. */
final class LocaleInfo {
    private LocaleInfo() {}

    static String[] languages(Context context) {
        String tags = context.getResources().getConfiguration().getLocales().toLanguageTags();
        return tags.split(",");
    }

    static Locale localeOf(Context context, String tag) {
        return tag == null
                ? context.getResources().getConfiguration().getLocales().get(0)
                : Locale.forLanguageTag(tag);
    }

    static String[] words(Locale locale) {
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

    static int firstWeekday(Locale locale) {
        return WeekFields.of(locale).getFirstDayOfWeek().getValue() - 1;
    }

    static boolean uses24Hours(Context context) {
        return DateFormat.is24HourFormat(context);
    }

    static String datePattern(String parts, Locale locale) {
        Locale gregorian = new Locale.Builder()
                .setLocale(locale)
                .setUnicodeLocaleKeyword("ca", "gregory")
                .build();
        return DateFormat.getBestDateTimePattern(gregorian, parts);
    }

    static String[] dateNames(String part, Locale locale) {
        DateFormatSymbols symbols = new DateFormatSymbols(new GregorianCalendar(), locale);
        int width = widthOf(part.length());
        switch (part.charAt(0)) {
            case 'M':
                return symbols.getMonths(DateFormatSymbols.FORMAT, width);
            case 'L':
                return symbols.getMonths(DateFormatSymbols.STANDALONE, width);
            case 'E':
                return fromMonday(symbols.getWeekdays(DateFormatSymbols.FORMAT, width));
            case 'c':
                return fromMonday(symbols.getWeekdays(DateFormatSymbols.STANDALONE, width));
            default:
                return symbols.getAmPmStrings();
        }
    }

    static String number(double value, int decimals, String unit, Locale locale) {
        NumberFormat format = formatOf(unit, locale);
        if (decimals >= 0) {
            format.setMinimumFractionDigits(decimals);
            format.setMaximumFractionDigits(decimals);
        }
        return format.format(value);
    }

    static String relativeTime(int count, String unit, Locale locale) {
        RelativeDateTimeFormatter formatter = RelativeDateTimeFormatter.getInstance(
                ULocale.forLocale(locale), null, RelativeDateTimeFormatter.Style.LONG,
                DisplayContext.CAPITALIZATION_FOR_BEGINNING_OF_SENTENCE);
        return formatter.format(
                count, RelativeDateTimeUnit.valueOf(unit.toUpperCase(Locale.ROOT)));
    }

    private static NumberFormat formatOf(String unit, Locale locale) {
        if (unit.isEmpty()) {
            return NumberFormat.getInstance(locale);
        }
        if (unit.equals("%")) {
            return NumberFormat.getPercentInstance(locale);
        }
        NumberFormat money = NumberFormat.getCurrencyInstance(locale);
        money.setCurrency(Currency.getInstance(unit));
        return money;
    }

    private static int widthOf(int letters) {
        switch (letters) {
            case 3:
                return DateFormatSymbols.ABBREVIATED;
            case 5:
                return DateFormatSymbols.NARROW;
            default:
                return DateFormatSymbols.WIDE;
        }
    }

    // The first name is empty, and the next one that of Sunday.
    private static String[] fromMonday(String[] names) {
        return new String[] {
            names[2], names[3], names[4], names[5], names[6], names[7], names[1]
        };
    }
}
