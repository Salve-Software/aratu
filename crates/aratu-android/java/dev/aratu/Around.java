package dev.aratu;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;
import org.json.JSONTokener;

import java.util.ArrayList;
import java.util.Collection;
import java.util.HashMap;
import java.util.Iterator;
import java.util.List;
import java.util.Map;
import java.util.function.Consumer;

/** What the activity gives the app, and what the app tells it. Native code has both as JSON. */
final class Around {
    private String given;
    private Consumer<Object> onGiven;
    private Consumer<Object> onAnswer;

    void give(Object value) {
        Consumer<Object> told;
        synchronized (this) {
            given = value == null ? null : write(value);
            told = onGiven;
            onGiven = null;
        }
        if (told != null) {
            told.accept(null);
        }
    }

    synchronized String given() {
        return given;
    }

    synchronized void follow(Consumer<Object> onGiven) {
        this.onGiven = onGiven;
    }

    synchronized void setOnAnswer(Consumer<Object> onAnswer) {
        this.onAnswer = onAnswer;
    }

    synchronized Consumer<Object> onAnswer() {
        return onAnswer;
    }

    // An array around it, as `org.json` writes no value by itself.
    private static String write(Object value) {
        Object wrapped = JSONObject.wrap(value);
        boolean isPlain = value instanceof String || value instanceof Number
                || value instanceof Boolean || value instanceof Map
                || value instanceof Collection || value.getClass().isArray()
                || value instanceof JSONObject || value instanceof JSONArray;
        if (wrapped == null || !isPlain) {
            throw new IllegalArgumentException("The value of an app is a String, a Number, a Boolean, "
                    + "or a List or a Map of these, and " + value + " is not.");
        }
        String array = new JSONArray().put(wrapped).toString();
        return array.substring(1, array.length() - 1);
    }

    static Object read(String json) {
        try {
            return plain(new JSONTokener(json).nextValue());
        } catch (JSONException invalid) {
            throw new IllegalArgumentException(json, invalid);
        }
    }

    private static Object plain(Object value) throws JSONException {
        if (value instanceof JSONObject) {
            JSONObject object = (JSONObject) value;
            Map<String, Object> map = new HashMap<>();
            for (Iterator<String> keys = object.keys(); keys.hasNext();) {
                String key = keys.next();
                map.put(key, plain(object.get(key)));
            }
            return map;
        }
        if (value instanceof JSONArray) {
            JSONArray array = (JSONArray) value;
            List<Object> list = new ArrayList<>();
            for (int at = 0; at < array.length(); at++) {
                list.add(plain(array.get(at)));
            }
            return list;
        }
        return value == JSONObject.NULL ? null : value;
    }
}
