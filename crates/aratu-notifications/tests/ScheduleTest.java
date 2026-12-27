package dev.aratu.notifications;

import java.time.DayOfWeek;
import java.time.LocalDate;
import java.time.LocalDateTime;
import java.time.ZoneId;

/** The moments of reminders on the clocks of two places. It needs no phone: `scripts/check_java.sh`. */
final class ScheduleTest {
    private static final ZoneId SAO_PAULO = ZoneId.of("America/Sao_Paulo");
    private static final ZoneId BERLIN = ZoneId.of("Europe/Berlin");
    private static final int HALF_PAST_SEVEN = 7 * 60 + 30;
    private static final int EACH_DAY = 0b111_1111;

    private ScheduleTest() {}

    public static void main(String[] arguments) {
        aReminderComesBackOnItsDays();
        aReminderKeepsItsTimeWhenTheClocksChange();
        aDayAndATimeAreThoseOfWhereTheUserIs();
        aMomentIsTheSameEverywhere();
    }

    private static void aReminderComesBackOnItsDays() {
        int days = bit(DayOfWeek.MONDAY) | bit(DayOfWeek.THURSDAY);
        Schedule reminder = Schedule.every(days, HALF_PAST_SEVEN);
        check(reminder, SAO_PAULO, "2026-01-15T07:29", "2026-01-15T07:30");
        check(reminder, SAO_PAULO, "2026-01-15T07:30", "2026-01-19T07:30");
        check(reminder, SAO_PAULO, "2026-01-19T10:00", "2026-01-22T07:30");
        Schedule thursdays = Schedule.every(bit(DayOfWeek.THURSDAY), HALF_PAST_SEVEN);
        check(thursdays, SAO_PAULO, "2026-01-15T07:30", "2026-01-22T07:30");
    }

    private static void aReminderKeepsItsTimeWhenTheClocksChange() {
        Schedule reminder = Schedule.every(EACH_DAY, HALF_PAST_SEVEN);
        check(reminder, BERLIN, "2026-03-28T07:30", "2026-03-29T07:30");
        check(reminder, BERLIN, "2026-10-24T07:30", "2026-10-25T07:30");
        Schedule inTheMissingHour = Schedule.every(EACH_DAY, 2 * 60 + 30);
        check(inTheMissingHour, BERLIN, "2026-03-28T02:30", "2026-03-29T03:30");
        check(inTheMissingHour, BERLIN, "2026-03-29T03:30", "2026-03-30T02:30");
    }

    private static void aDayAndATimeAreThoseOfWhereTheUserIs() {
        int day = (int) LocalDate.of(2026, 7, 4).toEpochDay();
        Schedule reminder = Schedule.on(day, HALF_PAST_SEVEN);
        for (ZoneId zone : new ZoneId[] {SAO_PAULO, BERLIN}) {
            check(reminder, zone, "2026-01-15T10:00", "2026-07-04T07:30");
        }
    }

    private static void aMomentIsTheSameEverywhere() {
        long moment = momentOf("2026-01-15T10:00", SAO_PAULO);
        check(Schedule.at(moment), BERLIN, "2026-01-01T00:00", "2026-01-15T14:00");
    }

    private static int bit(DayOfWeek day) {
        return 1 << day.ordinal();
    }

    private static long momentOf(String clock, ZoneId zone) {
        return LocalDateTime.parse(clock).atZone(zone).toInstant().toEpochMilli();
    }

    private static void check(Schedule schedule, ZoneId zone, String after, String expected) {
        long next = schedule.nextAfter(momentOf(after, zone), zone);
        if (next != momentOf(expected, zone)) {
            throw new AssertionError("after " + after + " in " + zone + ": "
                    + java.time.Instant.ofEpochMilli(next).atZone(zone) + ", and not " + expected);
        }
    }
}
