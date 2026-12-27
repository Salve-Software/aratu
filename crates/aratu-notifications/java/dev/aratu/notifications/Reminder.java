package dev.aratu.notifications;

import org.json.JSONException;
import org.json.JSONObject;

/** A notification for later, which is kept on the disk while its alarm is set. */
final class Reminder {
    final String id;
    final String title;
    final String body;
    final String link;
    final Schedule schedule;

    Reminder(String id, String title, String body, String link, Schedule schedule) {
        this.id = id;
        this.title = title;
        this.body = body;
        this.link = link;
        this.schedule = schedule;
    }

    static Reminder fromJson(String id, String json) throws JSONException {
        JSONObject object = new JSONObject(json);
        String link = object.has("link") ? object.getString("link") : null;
        return new Reminder(id, object.getString("title"), object.getString("body"), link,
                scheduleFrom(object));
    }

    private static Schedule scheduleFrom(JSONObject object) throws JSONException {
        if (object.has("weekdays")) {
            return Schedule.every(object.getInt("weekdays"), object.getInt("minute"));
        }
        if (object.has("day")) {
            return Schedule.on(object.getInt("day"), object.getInt("minute"));
        }
        return Schedule.at(object.getLong("time"));
    }

    String toJson() {
        try {
            JSONObject object = new JSONObject();
            object.put("title", title).put("body", body).put("link", link);
            if (schedule.repeats()) {
                object.put("weekdays", schedule.weekdayBits).put("minute", schedule.minuteOfDay);
            } else if (schedule.followsClock()) {
                object.put("day", schedule.epochDay).put("minute", schedule.minuteOfDay);
            } else {
                object.put("time", schedule.millis);
            }
            return object.toString();
        } catch (JSONException impossible) {
            throw new IllegalStateException(impossible);
        }
    }
}
