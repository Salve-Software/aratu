package dev.aratu.tests;

import android.accessibilityservice.AccessibilityService;
import android.annotation.TargetApi;
import android.appwidget.AppWidgetHost;
import android.appwidget.AppWidgetHostView;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProviderInfo;
import android.content.ComponentName;
import android.graphics.Bitmap;
import android.graphics.drawable.BitmapDrawable;
import android.os.Build;
import android.os.Bundle;
import android.util.SizeF;
import android.view.KeyEvent;
import android.view.View;
import android.view.View.MeasureSpec;
import android.view.ViewGroup;
import android.view.accessibility.AccessibilityNodeInfo;
import android.widget.ImageView;

import java.util.ArrayList;
import java.util.List;
import java.util.function.Supplier;

/** Has the `shopping` example draw its widget, on a home screen that is this test. */
public final class WidgetTest extends AppTest {
    private static final ComponentName WIDGET =
            new ComponentName("dev.aratu.shopping", "dev.aratu.widgets.Widget_to_buy");
    private static final boolean HAS_BOTH_LOOKS_AND_LINKS =
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.S;
    private static final String[] WIDTHS = {
        AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH
    };
    private static final String[] HEIGHTS = {
        AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT, AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT
    };
    private static final SizeF SMALL = new SizeF(170, 180);
    private static final SizeF LARGE = new SizeF(340, 380);

    private AppWidgetHost home;
    private int number;
    private AppWidgetHostView widget;

    public WidgetTest() {
        super("dev.aratu.shopping");
    }

    @Override
    protected void runTests() {
        String mode = shell("cmd uimode night").contains("yes") ? "yes" : "no";
        shell("cmd uimode night no");
        shell("appwidget grantbind --package dev.aratu.tests --user 0");
        home = onMainThread(() -> new AppWidgetHost(getContext(), 1));
        number = home.allocateAppWidgetId();
        try {
            check("Android knows the widget", manager().bindAppWidgetIdIfAllowed(
                    number, WIDGET, optionsFor(SMALL)));
            onMainThread(this::show);
            await("it is drawn while the app is closed", () -> says("Nothing to buy"));
            check("as large as its place", picture().getWidth() == toPixels((int) SMALL.getWidth())
                    && picture().getHeight() == toPixels((int) SMALL.getHeight()));
            check("in light colors", brightness(edge()) > LIGHT);
            if (HAS_BOTH_LOOKS_AND_LINKS) {
                goesDarkWithThePhone();
            }
            isDrawnAnewInAnotherTimeZone();
            showsWhatTheAppHas();
            readAllWindows();
            check("a tap opens the app", onMainThread(() -> shown().performClick()));
            waitFor("the app", () -> findText("Shopping"));
            if (HAS_BOTH_LOOKS_AND_LINKS) {
                check("and one on an item its screen",
                        onMainThread(() -> link("Milk").performClick()));
                waitFor("the item", () -> findText("How many"));
            }
        } finally {
            home.deleteAppWidgetId(number);
            shell("cmd uimode night " + mode);
        }
    }

    private void goesDarkWithThePhone() {
        shell("cmd uimode night yes");
        onMainThread(this::show);
        await("and in dark ones with the phone", () -> image() != null && brightness(edge()) < DARK);
        int around = shown().getBackgroundTintList().getDefaultColor();
        check("which are around the picture too", around == edge());
    }

    private void isDrawnAnewInAnotherTimeZone() {
        String zone = shell("getprop persist.sys.timezone").trim();
        Bitmap before = picture();
        try {
            shell("cmd alarm set-timezone " + (zone.equals("Asia/Tokyo") ? "UTC" : "Asia/Tokyo"));
            await("it is drawn again in another time zone", () -> picture() != before);
        } finally {
            shell("cmd alarm set-timezone " + zone);
        }
    }

    private void showsWhatTheAppHas() {
        openApp();
        AccessibilityNodeInfo field = waitFor("the field", () -> findFirst(AccessibilityNodeInfo::isEditable));
        tap(boundsOf(field));
        waitFor("the focus", () -> findFirst(node -> node.isEditable() && node.isFocused()));
        write(field, "Milk");
        waitFor("the text", () -> findText("Milk"));
        press(KeyEvent.KEYCODE_ENTER);
        await("it has what the app gave it", () -> says("1 to buy"));
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM) {
            await("and is shown in the list of widgets", this::isInTheList);
        }
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME);
        manager().updateAppWidgetOptions(number, optionsFor(LARGE));
        int wide = toPixels((int) LARGE.getWidth());
        await("it is drawn again as it is pulled larger", () -> picture().getWidth() == wide);
    }

    @TargetApi(Build.VERSION_CODES.VANILLA_ICE_CREAM)
    private boolean isInTheList() {
        int known = manager().getInstalledProvidersForPackage(app, null).get(0).generatedPreviewCategories;
        return known == AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN;
    }

    private AppWidgetManager manager() {
        return AppWidgetManager.getInstance(getContext());
    }

    private static Bundle optionsFor(SizeF size) {
        Bundle options = new Bundle();
        options.putParcelableArrayList(
                AppWidgetManager.OPTION_APPWIDGET_SIZES, new ArrayList<>(List.of(size)));
        for (String width : WIDTHS) {
            options.putInt(width, (int) size.getWidth());
        }
        for (String height : HEIGHTS) {
            options.putInt(height, (int) size.getHeight());
        }
        return options;
    }

    private Void show() {
        widget = home.createView(getContext(), number, manager().getAppWidgetInfo(number));
        home.startListening();
        return null;
    }

    private View shown() {
        return widget.findViewById(android.R.id.background);
    }

    private View link(String label) {
        int[] sides = {toPixels((int) LARGE.getWidth()), toPixels((int) LARGE.getHeight())};
        widget.measure(
                MeasureSpec.makeMeasureSpec(sides[0], MeasureSpec.EXACTLY),
                MeasureSpec.makeMeasureSpec(sides[1], MeasureSpec.EXACTLY));
        widget.layout(0, 0, sides[0], sides[1]);
        ViewGroup parts = (ViewGroup) ((ViewGroup) shown()).getChildAt(1);
        for (int at = 0; at < parts.getChildCount(); at++) {
            View part = parts.getChildAt(at);
            if (part.getContentDescription() != null
                    && label.contentEquals(part.getContentDescription())) {
                int margin = toPixels(16);
                check("the link is where its item is", part.getLeft() == margin
                        && part.getTop() > margin && part.getRight() == sides[0] - margin);
                return part;
            }
        }
        throw new AssertionError("no link of " + label);
    }

    private ImageView image() {
        View shown = onMainThread(this::shown);
        View first = shown == null ? null : ((ViewGroup) shown).getChildAt(0);
        return first instanceof ImageView && ((ImageView) first).getDrawable() != null ? (ImageView) first : null;
    }

    private int edge() {
        return picture().getPixel(picture().getWidth() / 2, 3);
    }

    private Bitmap picture() {
        return ((BitmapDrawable) image().getDrawable()).getBitmap();
    }

    private boolean says(String text) {
        ImageView image = image();
        return image != null && text.contentEquals(image.getContentDescription());
    }

    private <T> T onMainThread(Supplier<T> work) {
        List<T> result = new ArrayList<>();
        runOnMainSync(() -> result.add(work.get()));
        return result.get(0);
    }
}
