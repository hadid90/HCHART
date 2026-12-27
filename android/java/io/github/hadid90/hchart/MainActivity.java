package io.github.hadid90.hchart;

import android.app.NativeActivity;
import android.appwidget.AppWidgetManager;
import android.content.ComponentName;
import android.content.ContentValues;
import android.content.Intent;
import android.media.Ringtone;
import android.media.RingtoneManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.MediaStore;
import android.view.HapticFeedbackConstants;
import android.view.View;
import android.view.WindowInsets;
import android.view.inputmethod.InputMethodManager;
import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;

/** The app itself is native. This class only does what needs Android's own screens and services. */
public class MainActivity extends NativeActivity {
    private static final int EXPORT = 1;
    private static final int IMPORT = 2;
    private static final int LARGEST_FILE = 50_000_000;

    static {
        System.loadLibrary("hchart");
    }

    private String exportText = "";

    /** Hands a picked file's text (file = true) or a message for the user to the app. */
    private static native void reply(boolean file, String text);

    /** Something was tapped in a widget: a row, or with an empty symbol just the list. */
    private static native void open(String symbol, String name, String list);

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        if (b == null) {
            fromWidget(getIntent());
        }
    }

    @Override
    protected void onNewIntent(Intent i) {
        super.onNewIntent(i);
        fromWidget(i);
    }

    private static String extra(Intent i, String key) {
        String s = i.getStringExtra(key);
        return s == null ? "" : s;
    }

    private void fromWidget(Intent i) {
        boolean old = i != null && (i.getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0;
        if (i != null && i.hasExtra("list") && !old) {
            open(extra(i, "symbol"), extra(i, "name"), extra(i, "list"));
        }
    }

    void listsChanged() {
        int[] ids = ListWidget.all(this);
        if (ids.length > 0) {
            ListWidget.update(this, ids, null);
        }
    }

    void addWidget() {
        runOnUiThread(() -> {
            AppWidgetManager m = getSystemService(AppWidgetManager.class);
            if (!m.isRequestPinAppWidgetSupported() || !m.requestPinAppWidget(new ComponentName(this, ListWidget.class), null, null)) {
                reply(false, "Hold a free spot on your home screen, choose Widgets and look for HChart");
            }
        });
    }

    void exportFile(String text, String name) {
        exportText = text;
        Intent i = new Intent(Intent.ACTION_CREATE_DOCUMENT);
        i.addCategory(Intent.CATEGORY_OPENABLE);
        i.setType("application/json");
        i.putExtra(Intent.EXTRA_TITLE, name);
        open(i, EXPORT);
    }

    void importFile() {
        Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        i.addCategory(Intent.CATEGORY_OPENABLE);
        // Many file apps do not know the JSON type, so every file can be picked; the app checks the content.
        i.setType("*/*");
        open(i, IMPORT);
    }

    private void open(Intent i, int code) {
        runOnUiThread(() -> {
            try {
                startActivityForResult(i, code);
            } catch (RuntimeException e) {
                reply(false, "This device has no file picker");
            }
        });
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        super.onActivityResult(code, result, data);
        if (result != RESULT_OK || data == null || data.getData() == null) {
            return;
        }
        Uri uri = data.getData();
        String text = exportText;
        new Thread(() -> {
            try {
                if (code == EXPORT) {
                    try (OutputStream o = getContentResolver().openOutputStream(uri, "wt")) {
                        o.write(text.getBytes(StandardCharsets.UTF_8));
                    }
                    reply(false, "Exported your settings");
                } else if (code == IMPORT) {
                    reply(true, read(uri));
                }
            } catch (Exception e) {
                reply(false, "The file could not be used: " + e.getMessage());
            }
        }).start();
    }

    private String read(Uri uri) throws Exception {
        try (InputStream in = getContentResolver().openInputStream(uri)) {
            ByteArrayOutputStream all = new ByteArrayOutputStream();
            byte[] part = new byte[65536];
            for (int n; (n = in.read(part)) > 0; ) {
                all.write(part, 0, n);
                if (all.size() > LARGEST_FILE) {
                    throw new Exception("it is too large");
                }
            }
            return new String(all.toByteArray(), StandardCharsets.UTF_8);
        }
    }

    boolean savePicture(byte[] png, String name) throws Exception {
        if (Build.VERSION.SDK_INT < 29) {
            return false;
        }
        ContentValues v = new ContentValues();
        v.put(MediaStore.Images.Media.DISPLAY_NAME, name);
        v.put(MediaStore.Images.Media.MIME_TYPE, "image/png");
        v.put(MediaStore.Images.Media.RELATIVE_PATH, "Pictures/HChart");
        Uri uri = getContentResolver().insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, v);
        if (uri == null) {
            return false;
        }
        try (OutputStream o = getContentResolver().openOutputStream(uri)) {
            o.write(png);
        }
        return true;
    }

    void alertSound() {
        Ringtone r = RingtoneManager.getRingtone(this, RingtoneManager.getDefaultUri(RingtoneManager.TYPE_NOTIFICATION));
        if (r != null) {
            r.play();
        }
    }

    void buzz() {
        runOnUiThread(() -> getWindow().getDecorView().performHapticFeedback(HapticFeedbackConstants.LONG_PRESS));
    }

    private boolean typing;

    /** Shows or puts away the keyboard. One that does not come up, or goes at once, is asked for again. */
    void keyboard(boolean on) {
        runOnUiThread(() -> {
            typing = on;
            View v = getWindow().getDecorView();
            v.removeCallbacks(again);
            if (on) {
                showKeyboard();
                v.postDelayed(again, 350);
                v.postDelayed(again, 900);
            } else {
                getSystemService(InputMethodManager.class).hideSoftInputFromWindow(v.getWindowToken(), 0);
            }
        });
    }

    private final Runnable again = () -> {
        if (typing && hasWindowFocus() && !keyboardUp()) {
            showKeyboard();
        }
    };

    private void showKeyboard() {
        View v = getCurrentFocus();
        if (v == null) {
            v = getWindow().getDecorView();
        }
        getSystemService(InputMethodManager.class).showSoftInput(v, 0);
    }

    private boolean keyboardUp() {
        if (Build.VERSION.SDK_INT < 30) {
            return true; // Older versions do not tell.
        }
        WindowInsets i = getWindow().getDecorView().getRootWindowInsets();
        return i != null && i.isVisible(WindowInsets.Type.ime());
    }

    /** Dark symbols in the status bar on a light theme, and the other way round. */
    void setBars(boolean dark) {
        runOnUiThread(() -> {
            int light = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
            getWindow().getDecorView().setSystemUiVisibility(dark ? 0 : light);
        });
    }
}
