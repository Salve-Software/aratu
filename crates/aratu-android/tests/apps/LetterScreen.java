package dev.aratu.tests;

import android.app.Activity;
import android.os.Bundle;
import android.widget.TextView;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.stream.Collectors;

/** An app for letters, which reads the one that another app shows. */
public final class LetterScreen extends Activity {
    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        TextView shown = new TextView(this);
        shown.setText(read());
        setContentView(shown);
    }

    private String read() {
        try (BufferedReader letter = new BufferedReader(new InputStreamReader(
                getContentResolver().openInputStream(getIntent().getData()),
                StandardCharsets.UTF_8))) {
            return letter.lines().collect(Collectors.joining(" "));
        } catch (IOException | SecurityException refused) {
            return refused.toString();
        }
    }
}
