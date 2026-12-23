package dev.aratu.notifications;

import org.json.JSONException;
import org.json.JSONObject;

/** A notification and its time, which are kept on the disk while its alarm is set. */
final class Reminder {
    final String id;
    final String title;
    final String body;
    final String link;
    final long time;

    Reminder(String id, String title, String body, String link, long time) {
        this.id = id;
        this.title = title;
        this.body = body;
        this.link = link;
        this.time = time;
    }

    static Reminder fromJson(String id, String json) throws JSONException {
        JSONObject object = new JSONObject(json);
        String link = object.has("link") ? object.getString("link") : null;
        return new Reminder(id, object.getString("title"), object.getString("body"), link,
                object.getLong("time"));
    }

    String toJson() {
        try {
            return new JSONObject().put("title", title).put("body", body).put("link", link)
                    .put("time", time).toString();
        } catch (JSONException impossible) {
            throw new IllegalStateException(impossible);
        }
    }
}
