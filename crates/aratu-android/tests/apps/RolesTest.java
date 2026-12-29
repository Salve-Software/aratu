package dev.aratu.tests;

import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeInfo.CollectionInfo;
import android.view.accessibility.AccessibilityNodeInfo.CollectionItemInfo;

/** Reads the tabs of the `components` example as TalkBack does: what they are, and which of how many. */
public final class RolesTest extends AppTest {
    private static final String ROLE_NAME = "AccessibilityNodeInfo.roleDescription";

    public RolesTest() {
        super("dev.aratu.components");
    }

    @Override
    protected void runTests() {
        openApp();
        waitFor("the tabs", this::openTabs);
        AccessibilityNodeInfo settings = findText("Settings");
        checkEquals("what TalkBack calls it", "Tab",
                String.valueOf(settings.getExtras().getCharSequence(ROLE_NAME)));
        CollectionInfo bar = settings.getParent().getCollectionInfo();
        check("it is one of two in a row",
                bar != null && bar.getRowCount() == 1 && bar.getColumnCount() == 2);
        CollectionItemInfo place = settings.getCollectionItemInfo();
        check("and the second", place != null && place.getColumnIndex() == 1);
        check("the first is selected", findText("Notes").isSelected() && !settings.isSelected());
        check("a tap", settings.performAction(AccessibilityNodeInfo.ACTION_CLICK));
        waitFor("the second page", () -> findText("The settings"));
        check("the second is selected then", findText("Settings").isSelected());
    }

    private AccessibilityNodeInfo openTabs() {
        AccessibilityNodeInfo row = findText("Tabs");
        if (row != null) {
            row.performAction(AccessibilityNodeInfo.ACTION_CLICK);
        } else if (findText("Settings") == null) {
            findFirst(AccessibilityNodeInfo::isScrollable)
                    .performAction(AccessibilityNodeInfo.ACTION_SCROLL_FORWARD);
        }
        return findText("The notes") != null ? findText("Settings") : null;
    }
}
