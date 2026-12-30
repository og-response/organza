package org.organza;

import android.app.Activity;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.content.res.Resources;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.ImageDecoder;
import android.graphics.Insets;
import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.Typeface;
import android.graphics.fonts.Font;
import android.graphics.fonts.FontFamily;
import android.graphics.fonts.FontStyle;
import android.os.Build;
import android.os.Bundle;
import android.text.InputType;
import android.util.Log;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.accessibility.AccessibilityNodeProvider;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import android.widget.FrameLayout;
import java.io.File;
import java.io.IOException;
import java.lang.ref.WeakReference;
import java.nio.ByteBuffer;
import java.text.Bidi;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;

/**
 * Runs a program made with Organza on the screen of a phone. The program is an ordinary one, built for Android and put
 * into the app as {@code liborganza.so}, or under the name that {@code android.app.lib_name} gives in the manifest.
 *
 * <p>The methods marked as native are in {@code crates/organza-linux/src/sys/java.rs}: they tell the page what
 * happens, on the thread of the screen. The static ones below them are what the page asks for, on a thread of its own.
 */
public class OrganzaActivity extends Activity {
    private static final String TAG = "organza";
    /** The activity on the screen. The page goes on when the system makes another one. */
    private static WeakReference<OrganzaActivity> current = new WeakReference<>(null);
    private static ClipboardManager clipboard;
    private static int colour = Color.WHITE;

    private FrameLayout around;
    private Page page;

    static native void start();
    static native void place(Surface surface, int width, int height, float density);
    static native void touch(int what, float x, float y);
    static native void mouse(int what, float x, float y);
    static native void key(int code, int character, int held);
    static native void type(String text);
    static native void compose(String text);
    static native void seen(boolean isSeen);
    static native void focus(boolean hasKeyboard);
    /** Whether a service such as TalkBack listens. The page sends what it needs only then. */
    static native void listened(boolean isSo);
    /** Something that such a service wants of a node of the page. */
    static native void wish(long id, int what, float number, String text);

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        requestWindowFeature(Window.FEATURE_NO_TITLE);
        current = new WeakReference<>(this);
        clipboard = getSystemService(ClipboardManager.class);
        around = new FrameLayout(this);
        page = new Page(this);
        around.addView(page);
        around.setOnApplyWindowInsetsListener((view, insets) -> {
            keepFree(insets);
            return insets;
        });
        if (Build.VERSION.SDK_INT >= 30) {
            getWindow().setDecorFitsSystemWindows(false);
        } else {
            getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        }
        getWindow().setStatusBarColor(Color.TRANSPARENT);
        getWindow().setNavigationBarColor(Color.TRANSPARENT);
        setContentView(around);
        // Else the system lays a veil of its own under the buttons. The theme would undo this before there is a view.
        getWindow().setNavigationBarContrastEnforced(false);
        showColour();
        System.loadLibrary(library());
        start();
        page.reader.begin();
    }

    private String library() {
        try {
            ActivityInfo info = getPackageManager().getActivityInfo(getComponentName(), PackageManager.GET_META_DATA);
            String name = info.metaData == null ? null : info.metaData.getString("android.app.lib_name");
            return name == null ? "organza" : name;
        } catch (PackageManager.NameNotFoundException missing) {
            throw new IllegalStateException(missing);
        }
    }

    /** Keeps the page between the edges that the system has, and over the keyboard. */
    @SuppressWarnings("deprecation")
    private void keepFree(WindowInsets insets) {
        if (Build.VERSION.SDK_INT >= 30) {
            int kinds = WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime();
            Insets taken = insets.getInsets(kinds);
            around.setPadding(taken.left, taken.top, taken.right, taken.bottom);
        } else {
            around.setPadding(insets.getSystemWindowInsetLeft(), insets.getSystemWindowInsetTop(),
                    insets.getSystemWindowInsetRight(), insets.getSystemWindowInsetBottom());
        }
    }

    private void showColour() {
        around.setBackgroundColor(colour);
        boolean isLight = Color.luminance(colour) > 0.3;
        if (Build.VERSION.SDK_INT >= 30) {
            int bars = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                    | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            getWindow().getInsetsController().setSystemBarsAppearance(isLight ? bars : 0, bars);
        }
    }

    @Override
    protected void onStart() {
        super.onStart();
        seen(true);
    }

    @Override
    protected void onStop() {
        seen(false);
        super.onStop();
    }

    @Override
    protected void onDestroy() {
        page.reader.end();
        super.onDestroy();
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        focus(hasFocus);
    }

    /** The page takes the keys before the views do. Those of the phone itself, such as the volume, stay with it. */
    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        boolean isBack = event.getKeyCode() == KeyEvent.KEYCODE_BACK;
        if (event.isSystem() && !isBack) return super.dispatchKeyEvent(event);
        if (event.getAction() == KeyEvent.ACTION_DOWN) {
            int held = (event.isShiftPressed() ? 1 : 0) | (event.isCtrlPressed() ? 2 : 0) | (event.isAltPressed() ? 4 : 0);
            // With control the key is wanted, not what it would type.
            int character = event.getUnicodeChar(event.getMetaState() & ~KeyEvent.META_CTRL_MASK);
            key(event.getKeyCode(), character, held);
        } else if (event.getAction() == KeyEvent.ACTION_MULTIPLE && event.getCharacters() != null) {
            type(event.getCharacters());
        }
        return true;
    }

    /** The view of the page. */
    private static final class Page extends SurfaceView implements SurfaceHolder.Callback {
        private final float density;
        /** The finger that the page follows. */
        private int finger = MotionEvent.INVALID_POINTER_ID;
        final PageReader reader;

        Page(Context context) {
            super(context);
            density = getResources().getDisplayMetrics().density;
            reader = new PageReader(this, density);
            setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_YES);
            getHolder().addCallback(this);
            setFocusable(true);
            setFocusableInTouchMode(true);
            requestFocus();
        }

        @Override
        public void surfaceCreated(SurfaceHolder holder) {}

        @Override
        public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
            place(holder.getSurface(), width, height, density);
        }

        @Override
        public void surfaceDestroyed(SurfaceHolder holder) {
            place(null, 0, 0, density);
        }

        @Override
        public boolean onTouchEvent(MotionEvent event) {
            if (event.isFromSource(InputDevice.SOURCE_MOUSE)) return onMouse(event);
            int action = event.getActionMasked();
            int index = event.getActionIndex();
            switch (action) {
                case MotionEvent.ACTION_DOWN:
                    finger = event.getPointerId(0);
                    touch(0, event.getX() / density, event.getY() / density);
                    break;
                case MotionEvent.ACTION_MOVE:
                    int at = event.findPointerIndex(finger);
                    if (at >= 0) touch(1, event.getX(at) / density, event.getY(at) / density);
                    break;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_POINTER_UP:
                    if (event.getPointerId(index) != finger) break;
                    finger = MotionEvent.INVALID_POINTER_ID;
                    touch(2, event.getX(index) / density, event.getY(index) / density);
                    break;
                case MotionEvent.ACTION_CANCEL:
                    finger = MotionEvent.INVALID_POINTER_ID;
                    touch(3, event.getX() / density, event.getY() / density);
                    break;
                default:
            }
            return true;
        }

        @Override
        public boolean onGenericMotionEvent(MotionEvent event) {
            return event.isFromSource(InputDevice.SOURCE_MOUSE) ? onMouse(event) : super.onGenericMotionEvent(event);
        }

        @Override
        public AccessibilityNodeProvider getAccessibilityNodeProvider() {
            return reader;
        }

        @Override
        protected boolean dispatchHoverEvent(MotionEvent event) {
            return reader.hover(event) || super.dispatchHoverEvent(event);
        }

        @Override
        public boolean onHoverEvent(MotionEvent event) {
            return onMouse(event);
        }

        private boolean onMouse(MotionEvent event) {
            float x = event.getX() / density;
            float y = event.getY() / density;
            switch (event.getActionMasked()) {
                case MotionEvent.ACTION_HOVER_ENTER:
                case MotionEvent.ACTION_HOVER_MOVE:
                case MotionEvent.ACTION_MOVE:
                    mouse(0, x, y);
                    break;
                case MotionEvent.ACTION_HOVER_EXIT:
                    // It also leaves this way when a button goes down.
                    if (event.getButtonState() == 0) mouse(5, x, y);
                    break;
                case MotionEvent.ACTION_BUTTON_PRESS:
                    if (event.getActionButton() == MotionEvent.BUTTON_PRIMARY) mouse(1, x, y);
                    if (event.getActionButton() == MotionEvent.BUTTON_SECONDARY) mouse(3, x, y);
                    if (event.getActionButton() == MotionEvent.BUTTON_TERTIARY) mouse(4, x, y);
                    break;
                case MotionEvent.ACTION_BUTTON_RELEASE:
                    if (event.getActionButton() == MotionEvent.BUTTON_PRIMARY) mouse(2, x, y);
                    break;
                case MotionEvent.ACTION_SCROLL:
                    mouse(6, -event.getAxisValue(MotionEvent.AXIS_HSCROLL), event.getAxisValue(MotionEvent.AXIS_VSCROLL));
                    break;
                default:
            }
            return true;
        }

        @Override
        public boolean onCheckIsTextEditor() {
            return true;
        }

        @Override
        public InputConnection onCreateInputConnection(EditorInfo info) {
            info.inputType = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE
                    | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
            info.imeOptions = EditorInfo.IME_FLAG_NO_FULLSCREEN | EditorInfo.IME_FLAG_NO_EXTRACT_UI
                    | EditorInfo.IME_ACTION_NONE;
            return new Keyboard(this);
        }
    }

    /** What the keyboard on the screen writes to. The page keeps the text, so a keyboard knows none of it. */
    private static final class Keyboard extends BaseInputConnection {
        private String composed = "";

        Keyboard(View view) {
            super(view, false);
        }

        @Override
        public boolean commitText(CharSequence text, int caret) {
            composed = "";
            if (text.toString().equals("\n")) press(KeyEvent.KEYCODE_ENTER);
            else type(text.toString());
            return true;
        }

        @Override
        public boolean setComposingText(CharSequence text, int caret) {
            composed = text.toString();
            compose(composed);
            return true;
        }

        @Override
        public boolean finishComposingText() {
            if (!composed.isEmpty()) type(composed);
            composed = "";
            return true;
        }

        @Override
        public boolean deleteSurroundingText(int before, int after) {
            for (int i = 0; i < before; i++) press(KeyEvent.KEYCODE_DEL);
            for (int i = 0; i < after; i++) press(KeyEvent.KEYCODE_FORWARD_DEL);
            return true;
        }

        @Override
        public boolean deleteSurroundingTextInCodePoints(int before, int after) {
            return deleteSurroundingText(before, after);
        }

        private static void press(int code) {
            key(code, 0, 0);
        }
    }

    // What the page asks for, on its own thread.

    private static void onScreen(java.util.function.Consumer<OrganzaActivity> what) {
        OrganzaActivity activity = current.get();
        if (activity != null) activity.runOnUiThread(() -> what.accept(activity));
    }

    static void paint(int newColour) {
        onScreen(activity -> {
            colour = newColour;
            activity.showColour();
        });
    }

    static void keyboard(boolean shows) {
        onScreen(activity -> {
            InputMethodManager keyboards = activity.getSystemService(InputMethodManager.class);
            if (shows) {
                activity.page.requestFocus();
                keyboards.showSoftInput(activity.page, 0);
            } else {
                keyboards.hideSoftInputFromWindow(activity.page.getWindowToken(), 0);
            }
        });
    }

    /** The page has other nodes for the services. The bytes are only there until this returns. */
    static void read(ByteBuffer bytes) {
        List<PageReader.Node> nodes = PageReader.read(bytes);
        onScreen(activity -> activity.page.reader.take(nodes));
    }

    static void leave() {
        onScreen(activity -> activity.moveTaskToBack(true));
    }

    static int dark() {
        OrganzaActivity activity = current.get();
        Resources resources = activity == null ? Resources.getSystem() : activity.getResources();
        int night = resources.getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK;
        return night == Configuration.UI_MODE_NIGHT_YES ? 1 : 0;
    }

    static String copied() {
        ClipData data = clipboard.getPrimaryClip();
        OrganzaActivity activity = current.get();
        if (data == null || data.getItemCount() == 0 || activity == null) return null;
        CharSequence text = data.getItemAt(0).coerceToText(activity);
        return text == null ? null : text.toString();
    }

    static void copy(String text) {
        clipboard.setPrimaryClip(ClipData.newPlainText(null, text));
    }

    // The letters. The page asks for them on one thread only.

    /** A font file of the app. */
    private static final class Own {
        final int first;
        final int last;
        final boolean isItalic;
        final ByteBuffer file;

        Own(int first, int last, boolean isItalic, ByteBuffer file) {
            this.first = first;
            this.last = last;
            this.isItalic = isItalic;
            this.file = file;
        }

        int distance(int weight) {
            return Math.max(0, Math.max(first - weight, weight - last));
        }
    }

    private static final Map<String, List<Own>> OWN = new HashMap<>();
    private static final List<Paint> FONTS = new ArrayList<>();
    private static final Map<String, Integer> NUMBERS = new HashMap<>();
    private static final ThreadLocal<Bitmap> DRAWN = new ThreadLocal<>();

    static void add(String name, int first, int last, boolean isItalic, ByteBuffer file) {
        ByteBuffer kept = ByteBuffer.allocateDirect(file.capacity());
        kept.put(file).rewind();
        String key = name.toLowerCase(Locale.ROOT);
        OWN.computeIfAbsent(key, none -> new ArrayList<>()).add(new Own(first, last, isItalic, kept));
    }

    static int font(String family, int weight, boolean isItalic, float size) {
        String key = family + '/' + weight + '/' + isItalic + '/' + size;
        Integer known = NUMBERS.get(key);
        if (known != null) return known;
        Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.SUBPIXEL_TEXT_FLAG | Paint.LINEAR_TEXT_FLAG);
        // Letters stand where the page puts them, not on whole pixels.
        paint.setHinting(Paint.HINTING_OFF);
        paint.setColor(Color.WHITE);
        paint.setTextSize(size);
        paint.setTypeface(typeface(family, weight, isItalic));
        FONTS.add(paint);
        NUMBERS.put(key, FONTS.size() - 1);
        return FONTS.size() - 1;
    }

    private static Typeface typeface(String family, int weight, boolean isItalic) {
        String name = family.toLowerCase(Locale.ROOT);
        Own best = null;
        for (Own own : OWN.getOrDefault(name, new ArrayList<>())) {
            boolean isBetter = best == null || (own.isItalic == isItalic && best.isItalic != isItalic)
                    || (own.isItalic == best.isItalic && own.distance(weight) < best.distance(weight));
            if (isBetter) best = own;
        }
        try {
            if (best != null) return typeface(best, weight);
        } catch (IOException broken) {
            Log.w(TAG, "the font " + family, broken);
        }
        boolean isMono = false;
        for (String part : new String[] {"mono", "menlo", "consolas", "courier", "code"}) isMono |= name.contains(part);
        Typeface base = isMono ? Typeface.MONOSPACE : name.isEmpty() ? Typeface.DEFAULT : Typeface.create(name, Typeface.NORMAL);
        return Typeface.create(base, weight, isItalic);
    }

    private static Typeface typeface(Own own, int weight) throws IOException {
        int nearest = Math.max(own.first, Math.min(own.last, weight));
        FontStyle style = new FontStyle(nearest, own.isItalic ? FontStyle.FONT_SLANT_ITALIC : FontStyle.FONT_SLANT_UPRIGHT);
        Font.Builder font = new Font.Builder(own.file).setWeight(nearest).setSlant(style.getSlant());
        if (own.first < own.last) font.setFontVariationSettings("'wght' " + nearest);
        FontFamily family = new FontFamily.Builder(font.build()).build();
        // What it lacks comes from the fonts of the system.
        return new Typeface.CustomFallbackBuilder(family).setStyle(style).setSystemFallback("sans-serif").build();
    }

    static float reach(int font, boolean below) {
        Paint.FontMetrics metrics = FONTS.get(font).getFontMetrics();
        return below ? metrics.descent : -metrics.ascent;
    }

    static float width(int font, String text) {
        // Unlike `getRunAdvance`, `measureText` rounds up. But it has to be told which way each part runs: the letters of
        // Arabic have other shapes the other way.
        Paint paint = FONTS.get(font);
        int length = text.length();
        if (!Bidi.requiresBidi(text.toCharArray(), 0, length)) {
            return paint.getRunAdvance(text, 0, length, 0, length, false, length);
        }
        Bidi parts = new Bidi(text, Bidi.DIRECTION_DEFAULT_LEFT_TO_RIGHT);
        float sum = 0;
        for (int i = 0; i < parts.getRunCount(); i++) {
            int end = parts.getRunLimit(i);
            boolean isRightToLeft = parts.getRunLevel(i) % 2 == 1;
            sum += paint.getRunAdvance(text, parts.getRunStart(i), end, 0, length, isRightToLeft, end);
        }
        return sum;
    }

    static long picture(int font, String text, float scale, float shift, int most) {
        Paint paint = new Paint(FONTS.get(font));
        paint.setTextSize(paint.getTextSize() * scale);
        Rect ink = new Rect();
        paint.getTextBounds(text, 0, text.length(), ink);
        if (ink.isEmpty()) return 0;
        // Some letters have ink a little outside of what the system says.
        int left = (int) Math.floor(shift + ink.left) - 1;
        int right = (int) Math.ceil(shift + ink.right) + 1;
        int top = ink.top - 1;
        int bottom = ink.bottom + 1;
        if (right - left > most || bottom - top > most) return 0;
        Bitmap bitmap = Bitmap.createBitmap(right - left, bottom - top, Bitmap.Config.ARGB_8888);
        new Canvas(bitmap).drawText(text, shift - left, -top, paint);
        DRAWN.set(bitmap);
        return (left & 0xffffL) << 48 | (top & 0xffffL) << 32 | (right & 0xffffL) << 16 | (bottom & 0xffffL);
    }

    static long open(String path, int width, int height) {
        try {
            Bitmap bitmap = ImageDecoder.decodeBitmap(ImageDecoder.createSource(new File(path)), (decoder, info, from) -> {
                // Only then the pixels can be read.
                decoder.setAllocator(ImageDecoder.ALLOCATOR_SOFTWARE);
                double across = info.getSize().getWidth();
                double down = info.getSize().getHeight();
                double scale = Math.max(width / across, height / down);
                if (scale < 0.97) {
                    decoder.setTargetSize((int) Math.max(1, Math.ceil(across * scale)), (int) Math.max(1, Math.ceil(down * scale)));
                }
            });
            if (bitmap.getConfig() != Bitmap.Config.ARGB_8888) bitmap = bitmap.copy(Bitmap.Config.ARGB_8888, false);
            DRAWN.set(bitmap);
            return (long) bitmap.getWidth() << 32 | bitmap.getHeight();
        } catch (IOException broken) {
            Log.w(TAG, path, broken);
            return 0;
        }
    }

    static void pixels(ByteBuffer to) {
        // They lie in memory as red, green, blue and alpha, premultiplied.
        DRAWN.get().copyPixelsToBuffer(to);
        DRAWN.remove();
    }
}
