package org.organza;

import android.graphics.Rect;
import android.os.Build;
import android.os.Bundle;
import android.view.MotionEvent;
import android.view.View;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityManager;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction;
import android.view.accessibility.AccessibilityNodeProvider;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;

/**
 * What TalkBack and the other services find of the page: a view that is not there for each node of the page.
 *
 * <p>The page sends its nodes when something in them differs, and only while a service listens. The bytes are those of
 * {@code access_bytes.rs} in organza-shell. What a service wants goes to the page, which does it on its own thread: so an
 * answer here says that the page was asked.
 */
final class PageReader extends AccessibilityNodeProvider {
    /** What the page may be asked for: see {@code wish} in {@code access_bytes.rs}. */
    private static final int PRESS = 0;
    private static final int LOWER = 1;
    private static final int HIGHER = 2;
    private static final int NUMBER = 3;
    private static final int FOCUS = 4;
    private static final int TEXT = 5;
    private static final int SHOW = 6;
    private static final int FORWARD = 7;
    private static final int BACK = 8;

    /** The roles of Organza that are not like the others, by their places in its {@code Role}. */
    private static final int CHECK_BOX = 2;
    private static final int SWITCH = 3;
    private static final int SLIDER = 4;
    private static final int CHOICE = 5;
    private static final int DIALOG = 8;
    private static final int LIST = 9;
    private static final int RUN = 12;
    private static final int HEADING = 13;
    private static final int FIELD = 15;
    private static final int AREA = 16;
    private static final int TAB = 18;
    private static final int RADIO = 20;
    private static final int STATUS = 22;
    private static final int PASSWORD = 23;
    /** The views that a service knows, for each role. It has words of its own for them. */
    private static final String[] VIEWS = {"view.ViewGroup", "widget.Button", "widget.CheckBox", "widget.Switch",
        "widget.SeekBar", "widget.Spinner", "widget.ListView", "view.View", "app.Dialog", "widget.ListView",
        "view.ViewGroup", "widget.ImageView", "widget.TextView", "widget.TextView", "widget.Button", "widget.EditText",
        "widget.EditText", "widget.TabWidget", "view.View", "widget.RadioGroup", "widget.RadioButton",
        "widget.ProgressBar", "widget.TextView", "widget.EditText"};

    private static final int FOCUSABLE = 1;
    private static final int FOCUSED = 1 << 1;
    private static final int DISABLED = 1 << 2;
    private static final int SELECTED = 1 << 3;
    private static final int PRESSES = 1 << 4;
    private static final int STEPS = 1 << 5;
    private static final int OPENS = 1 << 6;
    private static final int OPEN = 1 << 7;
    private static final int TOGGLES = 1 << 8;
    private static final int ON = 1 << 9;
    private static final int HAS_NUMBER = 1 << 10;
    private static final int AWAY = 1 << 12;

    /** A node of the page. */
    static final class Node {
        long id;
        /** Its number for the system, which has only 32 bits for one. */
        int number;
        Node parent;
        int role;
        int flags;
        int index;
        /** In logical pixels, from the edges of the page. */
        float x;
        float y;
        float width;
        float height;
        float now;
        float min;
        float max;
        String label;
        String value;
        String help;
        final List<Node> inside = new ArrayList<>();

        boolean is(int flag) {
            return (flags & flag) != 0;
        }

        boolean takesText() {
            return role == FIELD || role == AREA || role == PASSWORD;
        }

        boolean isWhereIs(Node other) {
            return x == other.x && y == other.y && width == other.width && height == other.height;
        }

        boolean saysTheSameAs(Node other) {
            return flags == other.flags && now == other.now && label.equals(other.label) && value.equals(other.value);
        }
    }

    private final View page;
    private final float density;
    private final AccessibilityManager services;
    private final AccessibilityManager.AccessibilityStateChangeListener listener = OrganzaActivity::listened;
    private Map<Integer, Node> nodes = new LinkedHashMap<>();
    /** The numbers that nodes have got. One that goes takes its number along. */
    private Map<Long, Integer> numbers = new HashMap<>();
    private int last;
    /** The node that a service has come to, and the one under a finger that looks for something. */
    private int reached = View.NO_ID;
    private int touched = View.NO_ID;

    PageReader(View page, float density) {
        this.page = page;
        this.density = density;
        services = page.getContext().getSystemService(AccessibilityManager.class);
    }

    /** Tells the page whether somebody listens, from now on. The program is there. */
    void begin() {
        services.addAccessibilityStateChangeListener(listener);
        OrganzaActivity.listened(services.isEnabled());
    }

    void end() {
        services.removeAccessibilityStateChangeListener(listener);
    }

    /** Reads what the page sent. This runs on the thread of the page. */
    static List<Node> read(ByteBuffer bytes) {
        bytes.order(ByteOrder.LITTLE_ENDIAN);
        List<Node> all = new ArrayList<>();
        int count = bytes.getInt();
        ByteBuffer texts = bytes.duplicate();
        texts.position(4 + 64 * count);
        for (int i = 0; i < count; i++) {
            Node node = new Node();
            node.id = bytes.getLong();
            int parent = bytes.getInt();
            node.parent = parent < 0 ? null : all.get(parent);
            node.role = bytes.getInt();
            node.flags = bytes.getInt();
            node.index = bytes.getInt();
            node.x = bytes.getFloat();
            node.y = bytes.getFloat();
            node.width = bytes.getFloat();
            node.height = bytes.getFloat();
            node.now = bytes.getFloat();
            node.min = bytes.getFloat();
            node.max = bytes.getFloat();
            int label = bytes.getInt();
            int value = bytes.getInt();
            int help = bytes.getInt();
            node.label = text(texts, label);
            node.value = text(texts, value);
            node.help = text(texts, help);
            if (node.parent != null) node.parent.inside.add(node);
            all.add(node);
        }
        return all;
    }

    private static String text(ByteBuffer from, int size) {
        byte[] bytes = new byte[size];
        from.get(bytes);
        return new String(bytes, StandardCharsets.UTF_8);
    }

    /** Takes the nodes that the page sent, and tells the services what differs. */
    void take(List<Node> all) {
        Map<Integer, Node> before = nodes;
        Map<Long, Integer> known = numbers;
        nodes = new LinkedHashMap<>();
        numbers = new HashMap<>();
        boolean isOther = all.size() != before.size();
        for (Node node : all) {
            Integer number = known.get(node.id);
            node.number = number == null ? ++last : number;
            numbers.put(node.id, node.number);
            nodes.put(node.number, node);
            // The services keep what they were told, also where a node is.
            Node old = before.get(node.number);
            isOther |= old == null || !node.isWhereIs(old);
        }
        if (!services.isEnabled()) return;
        if (isOther) change(View.NO_ID, AccessibilityEvent.CONTENT_CHANGE_TYPE_SUBTREE);
        for (Node node : nodes.values()) {
            Node old = before.get(node.number);
            if (node.role == STATUS && !node.label.isEmpty() && (old == null || !old.label.equals(node.label))) {
                page.announceForAccessibility(node.label);
            }
            if (node.is(FOCUSED) && (old == null || !old.is(FOCUSED))) {
                send(node.number, AccessibilityEvent.TYPE_VIEW_FOCUSED);
            }
            if (old != null && !node.saysTheSameAs(old)) {
                int kind = AccessibilityEvent.CONTENT_CHANGE_TYPE_TEXT;
                if (Build.VERSION.SDK_INT >= 30) kind |= AccessibilityEvent.CONTENT_CHANGE_TYPE_STATE_DESCRIPTION;
                change(node.number, kind);
            }
        }
        if (reached != View.NO_ID && !nodes.containsKey(reached)) reached = View.NO_ID;
    }

    @Override
    public AccessibilityNodeInfo createAccessibilityNodeInfo(int number) {
        if (number == View.NO_ID) {
            AccessibilityNodeInfo info = AccessibilityNodeInfo.obtain(page);
            page.onInitializeAccessibilityNodeInfo(info);
            for (Node node : nodes.values()) if (node.parent == null) info.addChild(page, node.number);
            return info;
        }
        Node node = nodes.get(number);
        if (node == null) return null;
        AccessibilityNodeInfo info = AccessibilityNodeInfo.obtain(page, number);
        info.setPackageName(page.getContext().getPackageName());
        info.setClassName("android." + VIEWS[node.role]);
        if (node.parent == null) info.setParent(page);
        else info.setParent(page, node.parent.number);
        for (Node inside : node.inside) info.addChild(page, inside.number);
        info.setBoundsInScreen(place(node));
        // A swipe goes to what is scrolled away too. The page scrolls there then.
        info.setVisibleToUser(true);
        info.setImportantForAccessibility(true);
        info.setEnabled(!node.is(DISABLED));
        info.setSelected(node.is(SELECTED) || ((node.role == TAB || node.role == RADIO) && node.is(ON)));
        dress(info, node);
        act(info, node);
        return info;
    }

    /** What a service says of a node. */
    private void dress(AccessibilityNodeInfo info, Node node) {
        String label = node.label.isEmpty() ? null : node.label;
        if (node.takesText()) {
            info.setEditable(true);
            info.setMultiLine(node.role == AREA);
            info.setHintText(label);
            info.setPassword(node.role == PASSWORD);
            // The page does not say what a password is, nor whether there is one.
            boolean isHint = node.value.isEmpty() && node.role != PASSWORD;
            info.setShowingHintText(isHint);
            info.setText(isHint ? label : node.value);
        } else if (node.role == RUN || node.role == HEADING || node.role == STATUS) {
            info.setText(label);
        } else {
            info.setContentDescription(label);
            if (!node.value.isEmpty()) info.setText(node.value);
        }
        info.setHeading(node.role == HEADING);
        if (!node.help.isEmpty()) info.setTooltipText(node.help);
        if (node.role == DIALOG) info.setPaneTitle(label == null ? " " : label);
        boolean isToggle = node.role == CHECK_BOX || node.role == SWITCH || node.role == RADIO;
        if (isToggle || (node.is(TOGGLES) && node.role != TAB)) {
            info.setCheckable(true);
            info.setChecked(node.is(ON));
        }
        if (node.is(HAS_NUMBER)) {
            boolean isPart = node.min == 0 && node.max == 1;
            int kind = isPart ? AccessibilityNodeInfo.RangeInfo.RANGE_TYPE_PERCENT
                    : AccessibilityNodeInfo.RangeInfo.RANGE_TYPE_FLOAT;
            float scale = isPart ? 100 : 1;
            info.setRangeInfo(AccessibilityNodeInfo.RangeInfo.obtain(kind, node.min * scale, node.max * scale, node.now * scale));
        }
        if (node.index >= 0) {
            info.setCollectionItemInfo(AccessibilityNodeInfo.CollectionItemInfo.obtain(node.index, 1, 0, 1, false, node.is(SELECTED)));
        }
    }

    /** What a service can do with a node. */
    private void act(AccessibilityNodeInfo info, Node node) {
        boolean isReached = node.number == reached;
        info.setAccessibilityFocused(isReached);
        info.addAction(isReached ? AccessibilityAction.ACTION_CLEAR_ACCESSIBILITY_FOCUS
                : AccessibilityAction.ACTION_ACCESSIBILITY_FOCUS);
        info.addAction(AccessibilityAction.ACTION_SHOW_ON_SCREEN);
        info.setFocusable(node.is(FOCUSABLE));
        info.setFocused(node.is(FOCUSED));
        if (node.is(FOCUSABLE) && !node.is(FOCUSED)) info.addAction(AccessibilityAction.ACTION_FOCUS);
        boolean presses = node.is(PRESSES) || (node.takesText() && !node.is(DISABLED));
        info.setClickable(presses);
        if (presses) info.addAction(AccessibilityAction.ACTION_CLICK);
        if (node.takesText() && !node.is(DISABLED)) info.addAction(AccessibilityAction.ACTION_SET_TEXT);
        if (node.is(OPENS)) {
            info.addAction(node.is(OPEN) ? AccessibilityAction.ACTION_COLLAPSE : AccessibilityAction.ACTION_EXPAND);
        }
        if (node.role == SLIDER && node.is(STEPS)) info.addAction(AccessibilityAction.ACTION_SET_PROGRESS);
        if (node.is(STEPS) || node.role == LIST) {
            info.setScrollable(node.role == LIST);
            info.addAction(AccessibilityAction.ACTION_SCROLL_FORWARD);
            info.addAction(AccessibilityAction.ACTION_SCROLL_BACKWARD);
        }
    }

    private Rect place(Node node) {
        int[] corner = new int[2];
        page.getLocationOnScreen(corner);
        // Of what is scrolled away there is only a point, so that a finger does not find it.
        boolean isAway = node.is(AWAY);
        int left = corner[0] + Math.round(node.x * density);
        int top = corner[1] + Math.round(node.y * density);
        int right = isAway ? left + 1 : corner[0] + Math.round((node.x + node.width) * density);
        int bottom = isAway ? top + 1 : corner[1] + Math.round((node.y + node.height) * density);
        return new Rect(left, top, right, bottom);
    }

    @Override
    public AccessibilityNodeInfo findFocus(int focus) {
        if (focus == AccessibilityNodeInfo.FOCUS_ACCESSIBILITY) {
            return reached == View.NO_ID ? null : createAccessibilityNodeInfo(reached);
        }
        for (Node node : nodes.values()) if (node.is(FOCUSED)) return createAccessibilityNodeInfo(node.number);
        return null;
    }

    @Override
    public boolean performAction(int number, int action, Bundle more) {
        if (number == View.NO_ID) return page.performAccessibilityAction(action, more);
        Node node = nodes.get(number);
        if (node == null) return false;
        if (action == AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS) return reach(node);
        if (action == AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS) {
            if (reached != number) return false;
            reached = View.NO_ID;
            send(number, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED);
            return true;
        }
        if (action == AccessibilityNodeInfo.ACTION_CLICK || action == AccessibilityNodeInfo.ACTION_EXPAND
                || action == AccessibilityNodeInfo.ACTION_COLLAPSE) {
            wish(node, PRESS, 0, null);
            send(number, AccessibilityEvent.TYPE_VIEW_CLICKED);
            return true;
        }
        if (action == AccessibilityNodeInfo.ACTION_FOCUS) return wish(node, FOCUS, 0, null);
        if (action == AccessibilityNodeInfo.ACTION_SCROLL_FORWARD) return wish(node, node.is(STEPS) ? HIGHER : FORWARD, 0, null);
        if (action == AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD) return wish(node, node.is(STEPS) ? LOWER : BACK, 0, null);
        if (action == AccessibilityNodeInfo.ACTION_SET_TEXT) {
            CharSequence text = more == null ? null : more.getCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE);
            return wish(node, TEXT, 0, Objects.toString(text, ""));
        }
        if (action == AccessibilityAction.ACTION_SET_PROGRESS.getId() && more != null) {
            float to = more.getFloat(AccessibilityNodeInfo.ACTION_ARGUMENT_PROGRESS_VALUE);
            return wish(node, NUMBER, node.min == 0 && node.max == 1 ? to / 100 : to, null);
        }
        return action == AccessibilityAction.ACTION_SHOW_ON_SCREEN.getId() && wish(node, SHOW, 0, null);
    }

    private boolean wish(Node node, int what, float number, String text) {
        OrganzaActivity.wish(node.id, what, number, text);
        return true;
    }

    private boolean reach(Node node) {
        if (reached == node.number) return false;
        if (reached != View.NO_ID) send(reached, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED);
        reached = node.number;
        send(node.number, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED);
        if (node.is(AWAY)) wish(node, SHOW, 0, null);
        return true;
    }

    /** A finger moves over the page and looks for something. Whether a service follows it. */
    boolean hover(MotionEvent event) {
        if (!services.isTouchExplorationEnabled()) return false;
        int found = View.NO_ID;
        if (event.getActionMasked() != MotionEvent.ACTION_HOVER_EXIT) {
            float x = event.getX() / density;
            float y = event.getY() / density;
            // What comes later is over what came before, and what is in a box over the box.
            for (Node node : nodes.values()) {
                boolean isInside = x >= node.x && x < node.x + node.width && y >= node.y && y < node.y + node.height;
                if (isInside && !node.is(AWAY)) found = node.number;
            }
        }
        if (found != touched) {
            if (found != View.NO_ID) send(found, AccessibilityEvent.TYPE_VIEW_HOVER_ENTER);
            if (touched != View.NO_ID) send(touched, AccessibilityEvent.TYPE_VIEW_HOVER_EXIT);
            touched = found;
        }
        return true;
    }

    private void change(int number, int kind) {
        AccessibilityEvent event = AccessibilityEvent.obtain(AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED);
        event.setContentChangeTypes(kind);
        send(number, event);
    }

    private void send(int number, int type) {
        send(number, AccessibilityEvent.obtain(type));
    }

    private void send(int number, AccessibilityEvent event) {
        if (!services.isEnabled() || page.getParent() == null) return;
        event.setPackageName(page.getContext().getPackageName());
        Node node = nodes.get(number);
        if (node == null) {
            event.setSource(page);
        } else {
            event.setSource(page, number);
            event.setClassName("android." + VIEWS[node.role]);
            event.setEnabled(!node.is(DISABLED));
            event.setChecked(node.is(ON));
            if (!node.label.isEmpty()) event.getText().add(node.label);
        }
        page.getParent().requestSendAccessibilityEvent(page, event);
    }
}
