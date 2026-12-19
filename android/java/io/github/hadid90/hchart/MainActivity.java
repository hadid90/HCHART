package io.github.hadid90.hchart;

import android.app.NativeActivity;
import android.content.ContentValues;
import android.content.Intent;
import android.media.Ringtone;
import android.media.RingtoneManager;
import android.net.Uri;
import android.os.Build;
import android.provider.MediaStore;
import android.view.View;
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

    /** Dark symbols in the status bar on a light theme, and the other way round. */
    void setBars(boolean dark) {
        runOnUiThread(() -> {
            int light = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
            getWindow().getDecorView().setSystemUiVisibility(dark ? 0 : light);
        });
    }
}
