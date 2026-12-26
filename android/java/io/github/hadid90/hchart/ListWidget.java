package io.github.hadid90.hchart;

import android.app.AlarmManager;
import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.res.Configuration;
import android.graphics.Color;
import android.net.Uri;
import android.os.Build;
import android.os.SystemClock;
import android.text.format.DateFormat;
import android.util.Log;
import android.widget.RemoteViews;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Date;
import java.util.Iterator;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** The home screen widget: one of the app's lists with prices. The prices come from the same code as in the app. */
public class ListWidget extends AppWidgetProvider {
    private static final String REFRESH = "io.github.hadid90.hchart.REFRESH";
    static final String SECTION = "###";
    static final int DEFAULT_EVERY = 5;
    static final int DEFAULT_SEE = 15;

    /** These take a JSON list of symbols; see widget.rs. */
    static native String describe(String symbols);

    /** The rows for a list's items, with headings; `mode` is a place in WidgetSetup.GROUPS. */
    static native String arrange(String items, int mode);

    private static native String quotes(String symbols);

    private static native boolean logos(String symbols, String folder);

    static void load() {
        System.loadLibrary("hchart");
    }

    static SharedPreferences prefs(Context c) {
        return c.getSharedPreferences("widget", Context.MODE_PRIVATE);
    }

    static File logoFolder(Context c) {
        return new File(c.getFilesDir(), "logos");
    }

    /** What the app saved, or nothing when it has not been opened yet. */
    static JSONObject appData(Context c) {
        try {
            File f = new File(c.getFilesDir(), "HChart-settings.json");
            return new JSONObject(new String(Files.readAllBytes(f.toPath()), StandardCharsets.UTF_8));
        } catch (Exception e) {
            return new JSONObject();
        }
    }

    /** The list this widget shows. It is found by name; after a new name in the app, by its place. */
    static JSONObject list(Context c, JSONObject data, int id) {
        JSONArray all = data.optJSONArray("lists");
        if (all == null || all.length() == 0) {
            return new JSONObject();
        }
        SharedPreferences p = prefs(c);
        String name = p.getString("list" + id, null);
        for (int i = 0; i < all.length(); i++) {
            JSONObject l = all.optJSONObject(i);
            if (l != null && l.optString("name").equals(name)) {
                return l;
            }
        }
        int at = name == null ? data.optInt("list") : p.getInt("place" + id, 0);
        JSONObject l = all.optJSONObject(at < all.length() ? at : 0);
        return l == null ? new JSONObject() : l;
    }

    static JSONArray symbols(JSONObject list) {
        JSONArray out = new JSONArray();
        JSONArray items = list.optJSONArray("items");
        for (int i = 0; items != null && i < items.length(); i++) {
            String s = items.optJSONObject(i) == null ? "" : items.optJSONObject(i).optString("symbol");
            if (!s.isEmpty() && !s.startsWith(SECTION)) {
                out.put(s);
            }
        }
        return out;
    }

    static boolean dark(Context c, JSONObject data, int id) {
        int look = prefs(c).getInt("look" + id, 0);
        if (look != 0) {
            return look == 1;
        }
        JSONObject s = data.optJSONObject("settings");
        String mode = s == null ? "System" : s.optString("mode", "System");
        boolean night = (c.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
        return mode.equals("Dark") || (!mode.equals("Light") && night);
    }

    static int color(JSONArray rgb, int other) {
        return rgb == null || rgb.length() < 3 ? other : Color.rgb(rgb.optInt(0), rgb.optInt(1), rgb.optInt(2));
    }

    @Override
    public void onReceive(Context c, Intent i) {
        if (REFRESH.equals(i.getAction())) {
            update(c, new int[] {i.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, 0)}, goAsync());
        } else {
            super.onReceive(c, i);
        }
    }

    @Override
    public void onUpdate(Context c, AppWidgetManager m, int[] ids) {
        update(c, ids, goAsync());
    }

    @Override
    public void onDeleted(Context c, int[] ids) {
        SharedPreferences.Editor e = prefs(c).edit();
        for (int id : ids) {
            c.getSystemService(AlarmManager.class).cancel(refresh(c, id));
            for (String k : new String[] {"list", "place", "every", "look", "see", "group", "at"}) {
                e.remove(k + id);
            }
        }
        e.apply();
    }

    /** Ask for new prices on a thread of its own, show them, and set the clock for the next time. */
    static void update(Context c, int[] ids, PendingResult pending) {
        Context app = c.getApplicationContext();
        new Thread(() -> {
            try {
                load();
                JSONObject data = appData(app);
                for (int id : ids) {
                    // The next time is set first, so that nothing that goes wrong here ends the updates.
                    schedule(app, id);
                    String symbols = symbols(list(app, data, id)).toString();
                    show(app, data, id, true);
                    boolean ok = keep(app, quotes(symbols));
                    if (ok) {
                        prefs(app).edit().putLong("at" + id, System.currentTimeMillis()).apply();
                    }
                    show(app, data, id, false);
                    if (logos(symbols, logoFolder(app).getPath())) {
                        show(app, data, id, false);
                    }
                }
            } catch (Exception | UnsatisfiedLinkError e) {
                Log.e("HChart", "widget", e);
            } finally {
                if (pending != null) {
                    pending.finish();
                }
            }
        }).start();
    }

    /** Remember the prices that came in; older ones stay for symbols that gave no answer. */
    private static boolean keep(Context c, String text) throws JSONException {
        JSONObject q = new JSONObject(text);
        SharedPreferences.Editor e = c.getSharedPreferences("quotes", Context.MODE_PRIVATE).edit();
        for (Iterator<String> k = q.keys(); k.hasNext(); ) {
            String s = k.next();
            e.putString(s, q.getJSONObject(s).toString());
        }
        e.commit();
        return q.length() > 0;
    }

    static PendingIntent refresh(Context c, int id) {
        Intent i = new Intent(c, ListWidget.class).setAction(REFRESH).putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id);
        return PendingIntent.getBroadcast(c, id, i, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
    }

    /** This clock does not wake a sleeping phone: the update then happens as soon as it wakes up. */
    static void schedule(Context c, int id) {
        int every = prefs(c).getInt("every" + id, DEFAULT_EVERY);
        AlarmManager a = c.getSystemService(AlarmManager.class);
        a.cancel(refresh(c, id));
        if (every > 0) {
            a.set(AlarmManager.ELAPSED_REALTIME, SystemClock.elapsedRealtime() + every * 60_000L, refresh(c, id));
        }
    }

    static int[] all(Context c) {
        return AppWidgetManager.getInstance(c).getAppWidgetIds(new ComponentName(c, ListWidget.class));
    }

    static void show(Context c, JSONObject data, int id, boolean busy) {
        SharedPreferences p = prefs(c);
        boolean dark = dark(c, data, id);
        int text = dark ? 0xFFE6E9F0 : 0xFF181C26;
        int muted = dark ? 0xFF9EA2AE : 0xFF545A68;
        JSONObject list = list(c, data, id);
        String name = list.optString("name", "HChart");
        JSONObject set = data.optJSONObject("settings");
        JSONObject accent = set == null ? null : set.optJSONObject("accent");

        RemoteViews v = new RemoteViews(c.getPackageName(), R.layout.widget);
        v.setImageViewResource(R.id.base, dark ? R.drawable.w_dark : R.drawable.w_light);
        v.setInt(R.id.base, "setImageAlpha", 255 - p.getInt("see" + id, DEFAULT_SEE) * 235 / 100);
        v.setInt(R.id.glow, "setColorFilter", color(accent == null ? null : accent.optJSONArray("Custom"), 0xFF2962FF));
        v.setTextViewText(R.id.title, name);
        v.setTextColor(R.id.title, text);
        long at = p.getLong("at" + id, 0);
        v.setTextViewText(R.id.time, busy ? "Updating" : at == 0 ? "No connection" : DateFormat.getTimeFormat(c).format(new Date(at)));
        v.setTextColor(R.id.time, muted);
        v.setInt(R.id.refresh, "setColorFilter", muted);
        v.setInt(R.id.setup, "setColorFilter", muted);
        v.setTextColor(R.id.empty, muted);
        v.setTextViewText(R.id.empty, data.has("lists") ? "This list is empty. Add symbols in the app." : "Open HChart once to fill this widget.");

        Intent rows = new Intent(c, WidgetRows.class).putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id);
        rows.setData(Uri.parse(rows.toUri(Intent.URI_INTENT_SCHEME)));
        v.setRemoteAdapter(R.id.rows, rows);
        v.setEmptyView(R.id.rows, R.id.empty);
        v.setOnClickPendingIntent(R.id.refresh, refresh(c, id));
        Intent setup = new Intent(c, WidgetSetup.class).putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        v.setOnClickPendingIntent(R.id.setup, PendingIntent.getActivity(c, id, setup, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE));
        Intent open = new Intent(c, MainActivity.class).setAction("list" + id).putExtra("list", name).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        v.setOnClickPendingIntent(R.id.title, PendingIntent.getActivity(c, id, open, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE));
        // Each row adds its symbol to this one, so it has to be changeable.
        Intent row = new Intent(c, MainActivity.class).setAction("row" + id).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        int change = Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0;
        v.setPendingIntentTemplate(R.id.rows, PendingIntent.getActivity(c, id, row, PendingIntent.FLAG_UPDATE_CURRENT | change));
        AppWidgetManager m = AppWidgetManager.getInstance(c);
        m.updateAppWidget(id, v);
        m.notifyAppWidgetViewDataChanged(id, R.id.rows);
    }
}
