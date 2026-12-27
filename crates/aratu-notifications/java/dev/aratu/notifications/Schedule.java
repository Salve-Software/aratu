package dev.aratu.notifications;

import java.time.Instant;
import java.time.LocalDate;
import java.time.LocalTime;
import java.time.ZoneId;

/**
 * When a notification is shown: at a moment, or when the clock of the user shows a time, on one day or on
 * some days of each week. Monday has the first bit of those.
 */
final class Schedule {
    private static final int NO_TIME = -1;
    private static final int DAYS_OF_A_WEEK = 7;
    private static final int MINUTES_OF_AN_HOUR = 60;

    final long millis;
    final int weekdayBits;
    final int epochDay;
    final int minuteOfDay;

    private Schedule(long millis, int weekdayBits, int epochDay, int minuteOfDay) {
        this.millis = millis;
        this.weekdayBits = weekdayBits;
        this.epochDay = epochDay;
        this.minuteOfDay = minuteOfDay;
    }

    static Schedule after(long delayMillis) {
        return at(System.currentTimeMillis() + delayMillis);
    }

    static Schedule at(long millis) {
        return new Schedule(millis, 0, 0, NO_TIME);
    }

    static Schedule on(int epochDay, int minuteOfDay) {
        return new Schedule(0, 0, epochDay, minuteOfDay);
    }

    static Schedule every(int weekdayBits, int minuteOfDay) {
        return new Schedule(0, weekdayBits, 0, minuteOfDay);
    }

    boolean followsClock() {
        return minuteOfDay != NO_TIME;
    }

    boolean repeats() {
        return weekdayBits != 0;
    }

    long nextAfter(long moment, ZoneId zone) {
        if (!followsClock()) {
            return millis;
        }
        if (!repeats()) {
            return momentOn(LocalDate.ofEpochDay(epochDay), zone);
        }
        LocalDate today = Instant.ofEpochMilli(moment).atZone(zone).toLocalDate();
        for (int days = 0; days <= DAYS_OF_A_WEEK; days++) {
            LocalDate day = today.plusDays(days);
            long next = momentOn(day, zone);
            if (isAsked(day) && next > moment) {
                return next;
            }
        }
        throw new IllegalStateException("no day of the week in " + weekdayBits);
    }

    private boolean isAsked(LocalDate day) {
        return (weekdayBits >> day.getDayOfWeek().ordinal() & 1) != 0;
    }

    private long momentOn(LocalDate day, ZoneId zone) {
        LocalTime time = LocalTime.of(
                minuteOfDay / MINUTES_OF_AN_HOUR, minuteOfDay % MINUTES_OF_AN_HOUR);
        return day.atTime(time).atZone(zone).toInstant().toEpochMilli();
    }
}
