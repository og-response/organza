package org.organza.phone;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.graphics.Rect;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction;
import java.util.ArrayList;
import java.util.List;
import java.util.function.BooleanSupplier;

/**
 * Uses the widgets page as TalkBack does, by what the system knows of it, and not by its pixels. {@code use.mjs} starts it
 * and reads the lines that it gives.
 */
public final class Reader extends Instrumentation {
    private final StringBuilder lines = new StringBuilder("\n");

    @Override
    public void onCreate(Bundle arguments) {
        super.onCreate(arguments);
        start();
    }

    @Override
    public void onStart() {
        Bundle result = new Bundle();
        try {
            use();
        } catch (RuntimeException broken) {
            check("the test ends: " + broken, false);
        }
        result.putString(REPORT_KEY_STREAMRESULT, lines.toString());
        finish(Activity.RESULT_OK, result);
    }

    private void use() {
        // Before this the system tells no service of the page.
        getUiAutomation();
        Intent intent = new Intent(Intent.ACTION_MAIN).setClassName(getTargetContext(), "org.organza.OrganzaActivity");
        startActivitySync(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));

        until("a service finds the button", () -> find("Save") != null);
        check("and that it can be pressed", find("Save").isClickable());
        check("and the texts", find("Buttons") != null && find("Row 1") != null);
        check("and what is in a field", find("Ada Lovelace") != null && find("Ada Lovelace").isEditable());

        check("a box is not checked", !find("Newsletter").isChecked());
        find("Newsletter").performAction(AccessibilityNodeInfo.ACTION_CLICK);
        until("a service checks it", () -> find("Newsletter").isChecked());

        check("it finds the sliders", sliders().size() == 3);
        check("and where one is", percent() == 40);
        sliders().get(1).performAction(AccessibilityNodeInfo.ACTION_SCROLL_FORWARD);
        until("it sets one higher", () -> percent() > 40);
        Bundle to = new Bundle();
        to.putFloat(AccessibilityNodeInfo.ACTION_ARGUMENT_PROGRESS_VALUE, 80);
        sliders().get(1).performAction(AccessibilityAction.ACTION_SET_PROGRESS.getId(), to);
        until("and to a number", () -> Math.abs(percent() - 80) <= 5);

        Bundle text = new Bundle();
        text.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, "Grace");
        find("Ada Lovelace").performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, text);
        until("it writes into a field", () -> find("Grace") != null);

        check("a row is scrolled away", width("Row 12") <= 1);
        find("Row 12").performAction(AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS);
        until("the page scrolls to where it goes", () -> width("Row 12") > 1);
        check("and it is there", find("Row 12").isAccessibilityFocused());
    }

    private void check(String name, boolean isTrue) {
        lines.append(isTrue ? "ok   " : "FAIL ").append(name).append('\n');
    }

    private void until(String name, BooleanSupplier isTrue) {
        long end = SystemClock.uptimeMillis() + 15_000;
        while (!isTrue.getAsBoolean() && SystemClock.uptimeMillis() < end) SystemClock.sleep(100);
        check(name, isTrue.getAsBoolean());
    }

    private List<AccessibilityNodeInfo> all() {
        List<AccessibilityNodeInfo> found = new ArrayList<>();
        AccessibilityNodeInfo root = getUiAutomation().getRootInActiveWindow();
        if (root != null) found.add(root);
        for (int i = 0; i < found.size(); i++) {
            AccessibilityNodeInfo node = found.get(i);
            for (int c = 0; c < node.getChildCount(); c++) if (node.getChild(c) != null) found.add(node.getChild(c));
        }
        return found;
    }

    private AccessibilityNodeInfo find(String words) {
        for (AccessibilityNodeInfo node : all()) {
            if (words.contentEquals(String.valueOf(node.getText()))) return node;
            if (words.contentEquals(String.valueOf(node.getContentDescription()))) return node;
        }
        return null;
    }

    private List<AccessibilityNodeInfo> sliders() {
        List<AccessibilityNodeInfo> found = all();
        found.removeIf(node -> !"android.widget.SeekBar".contentEquals(String.valueOf(node.getClassName())));
        return found;
    }

    private int percent() {
        return Math.round(sliders().get(1).getRangeInfo().getCurrent());
    }

    private int width(String words) {
        Rect place = new Rect();
        find(words).getBoundsInScreen(place);
        return place.width();
    }
}
