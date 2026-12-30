//! An appointment as a file that the calendars of computers read. <https://www.rfc-editor.org/rfc/rfc5545>

use std::path::PathBuf;
use std::{fs, io};

use aratu_ui::Moment;

use crate::appointments::{Appointment, Span};
use crate::cache_directory;

const LONGEST_LINE: usize = 72;

pub(crate) fn write(appointment: &Appointment) -> io::Result<PathBuf> {
    let folder = cache_directory();
    let file = folder.join("Appointment.ics");
    fs::create_dir_all(folder)?;
    fs::write(&file, text_of(appointment, Moment::now()))?;
    Ok(file)
}

fn text_of(appointment: &Appointment, now: Moment) -> String {
    let day = |day: aratu_ui::Date| format!(";VALUE=DATE:{}", day.to_string().replace('-', ""));
    let moment = |moment| format!(":{}", clock_of(moment));
    let (begins, ends) = match appointment.time {
        Span::Hours(begins, ends) => (moment(begins), moment(ends)),
        Span::Days(first, last) => (day(first), day(last.add_days(1))),
    };
    let texts = [&appointment.title, &appointment.place, &appointment.notes];
    let [title, place, notes] = texts.map(|text| escaped(text));
    let lines = [
        "BEGIN:VCALENDAR".into(),
        "VERSION:2.0".into(),
        "PRODID:-//Aratu//EN".into(),
        "BEGIN:VEVENT".into(),
        format!("UID:{}@aratu", now.unix_millis()),
        format!("DTSTAMP:{}", clock_of(now)),
        format!("DTSTART{begins}"),
        format!("DTEND{ends}"),
        format!("SUMMARY:{title}"),
        format!("LOCATION:{place}"),
        format!("DESCRIPTION:{notes}"),
        "END:VEVENT".into(),
        "END:VCALENDAR".into(),
    ];
    lines.iter().map(|line: &String| folded(line)).collect()
}

fn clock_of(moment: Moment) -> String {
    let text = moment.to_string().replace(['-', ':'], "");
    let seconds = text.split('.').next().unwrap_or_default();
    format!("{seconds}Z")
}

fn escaped(text: &str) -> String {
    let text = text.replace('\\', "\\\\").replace('\r', "");
    let text = text.replace(';', "\\;").replace(',', "\\,");
    text.replace('\n', "\\n")
}

// A line goes on in the next one after a space, and no letter is cut.
fn folded(line: &str) -> String {
    let mut text = String::new();
    let mut length = 0;
    for letter in line.chars() {
        length += letter.len_utf8();
        if length > LONGEST_LINE {
            text.push_str("\r\n ");
            length = 1 + letter.len_utf8();
        }
        text.push(letter);
    }
    text + "\r\n"
}

#[cfg(test)]
mod tests {
    use aratu_ui::Date;

    use super::*;

    fn moment(text: &str) -> Moment {
        text.parse().expect("a moment")
    }

    #[test]
    fn a_calendar_reads_when_and_where_it_is() {
        let [begins, ends] = ["2026-03-09T12:00:00Z", "2026-03-09T13:30:00Z"].map(moment);
        let visit = Appointment::new("Dana; and Leo", begins, ends);
        let visit = visit.place("Pier 3, Florianópolis").notes("Charts\nTides");
        let text = text_of(&visit, moment("2026-03-01T08:00:00Z"));
        for line in [
            "DTSTAMP:20260301T080000Z",
            "DTSTART:20260309T120000Z",
            "DTEND:20260309T133000Z",
            "SUMMARY:Dana\\; and Leo",
            "LOCATION:Pier 3\\, Florianópolis",
            "DESCRIPTION:Charts\\nTides",
        ] {
            assert!(
                text.contains(&format!("\r\n{line}\r\n")),
                "{line} in {text}"
            );
        }
    }

    #[test]
    fn days_end_before_the_day_after_them() {
        let day = |day| Date::new(2026, 2, day).expect("a day");
        let away = Appointment::on_days("At sea", day(27), day(28));
        let text = text_of(&away, Moment::now());
        assert!(text.contains("DTSTART;VALUE=DATE:20260227\r\nDTEND;VALUE=DATE:20260301\r\n"));
    }

    #[test]
    fn a_long_line_goes_on_in_the_next_one() {
        let title = "Maré é ".repeat(30);
        let text = folded(&format!("SUMMARY:{title}"));
        assert!(text.split("\r\n").all(|line| line.len() <= 75));
        assert_eq!(text.replace("\r\n ", ""), format!("SUMMARY:{title}\r\n"));
    }
}
