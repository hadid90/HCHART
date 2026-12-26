package io.github.hadid90.hchart;

import android.app.Activity;
import android.appwidget.AppWidgetManager;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.res.ColorStateList;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.TextView;
import org.json.JSONArray;
import org.json.JSONObject;

/** The settings of one widget: its list, how often it updates, and its look. */
public class WidgetSetup extends Activity {
    private static final int[] EVERY = {1, 5, 15, 30, 60, 0};
    private static final String[] EVERY_NAMES = {"1 minute", "5 minutes", "15 minutes", "30 minutes", "1 hour", "Only by hand"};
    private static final String[] LOOKS = {"Like the app", "Dark", "Light"};
    private static final String[] GROUPS = {"Automatic", "Asset type", "My sections", "No groups"};
    private static final int TEXT = 0xFFE6E9F0;
    private static final int MUTED = 0xFF9EA2AE;

    private int id;
    private int accent;
    private int list;
    private int every;
    private int look;
    private int group;

    private interface Choose {
        void at(int i);
    }

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        // Without a tap on Done, a new widget is not added.
        setResult(RESULT_CANCELED);
        id = getIntent().getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, 0);
        if (id == 0) {
            finish();
            return;
        }
        SharedPreferences p = ListWidget.prefs(this);
        JSONObject data = ListWidget.appData(this);
        JSONObject set = data.optJSONObject("settings");
        JSONObject a = set == null ? null : set.optJSONObject("accent");
        accent = ListWidget.color(a == null ? null : a.optJSONArray("Custom"), 0xFF2962FF);
        JSONArray lists = data.optJSONArray("lists");
        String[] names = new String[lists == null ? 0 : lists.length()];
        String now = ListWidget.list(this, data, id).optString("name");
        for (int i = 0; i < names.length; i++) {
            names[i] = lists.optJSONObject(i) == null ? "" : lists.optJSONObject(i).optString("name");
            if (names[i].equals(now)) {
                list = i;
            }
        }
        every = 1;
        for (int i = 0; i < EVERY.length; i++) {
            if (EVERY[i] == p.getInt("every" + id, ListWidget.DEFAULT_EVERY)) {
                every = i;
            }
        }
        look = p.getInt("look" + id, 0);
        group = p.getInt("group" + id, 0);

        LinearLayout all = new LinearLayout(this);
        all.setOrientation(LinearLayout.VERTICAL);
        all.setPadding(dp(18), dp(18), dp(18), dp(24));
        TextView title = label("Widget", 26, TEXT);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        all.addView(title);

        LinearLayout card = card(all, "List");
        if (names.length == 0) {
            card.addView(label("Open HChart once, then your lists are here.", 14, MUTED));
        } else {
            choices(card, names, names.length > 3 ? 2 : 1, list, i -> list = i);
        }
        card = card(all, "Group by");
        choices(card, GROUPS, 2, group, i -> group = i);
        TextView how = label("Automatic sorts by type, such as crypto, stocks and currencies. A list with your own sections keeps those.", 12.5f, MUTED);
        how.setPadding(dp(2), dp(8), 0, 0);
        card.addView(how);
        card = card(all, "Update the prices every");
        choices(card, EVERY_NAMES, 2, every, i -> every = i);
        TextView note = label("Android may stretch this a little. While the screen is off the widget rests, and catches up when you turn it on. The round arrow on the widget updates it at once.", 12.5f, MUTED);
        note.setPadding(dp(2), dp(8), 0, 0);
        card.addView(note);
        card = card(all, "Look");
        choices(card, LOOKS, 3, look, i -> look = i);
        TextView see = label("See-through", 14, TEXT);
        see.setPadding(dp(2), dp(12), 0, dp(6));
        card.addView(see);
        SeekBar bar = new SeekBar(this);
        bar.setMax(100);
        bar.setProgress(p.getInt("see" + id, ListWidget.DEFAULT_SEE));
        bar.setProgressTintList(ColorStateList.valueOf(accent));
        bar.setThumbTintList(ColorStateList.valueOf(accent));
        card.addView(bar);

        TextView done = label("Done", 17, 0xFFFFFFFF);
        done.setGravity(Gravity.CENTER);
        done.setTypeface(Typeface.DEFAULT_BOLD);
        done.setBackground(glass(accent, accent, 16));
        done.setOnClickListener(v -> {
            SharedPreferences.Editor e = p.edit();
            if (names.length > 0) {
                e.putString("list" + id, names[list]).putInt("place" + id, list);
            }
            e.putInt("every" + id, EVERY[every]).putInt("look" + id, look).putInt("group" + id, group).putInt("see" + id, bar.getProgress()).commit();
            ListWidget.update(this, new int[] {id}, null);
            setResult(RESULT_OK, new Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id));
            finish();
        });
        all.addView(done, size(-1, dp(52), 18));
        ScrollView scroll = new ScrollView(this);
        scroll.setFitsSystemWindows(true);
        scroll.addView(all);
        setContentView(scroll);
    }

    private int dp(float x) {
        return Math.round(x * getResources().getDisplayMetrics().density);
    }

    private LinearLayout.LayoutParams size(int w, int h, int top) {
        LinearLayout.LayoutParams l = new LinearLayout.LayoutParams(w, h);
        l.topMargin = dp(top);
        return l;
    }

    private TextView label(String text, float size, int color) {
        TextView t = new TextView(this);
        t.setText(text);
        t.setTextSize(size);
        t.setTextColor(color);
        return t;
    }

    private GradientDrawable glass(int top, int bottom, int round) {
        GradientDrawable d = new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, new int[] {top, bottom});
        d.setCornerRadius(dp(round));
        d.setStroke(dp(1), 0x30FFFFFF);
        return d;
    }

    private LinearLayout card(LinearLayout all, String title) {
        LinearLayout c = new LinearLayout(this);
        c.setOrientation(LinearLayout.VERTICAL);
        c.setPadding(dp(14), dp(12), dp(14), dp(14));
        c.setBackground(glass(0x24FFFFFF, 0x0CFFFFFF, 18));
        TextView t = label(title, 15, TEXT);
        t.setTypeface(Typeface.DEFAULT_BOLD);
        t.setPadding(dp(2), 0, 0, dp(2));
        c.addView(t);
        all.addView(c, size(-1, -2, 14));
        return c;
    }

    /** Buttons of which one is chosen, `across` in a row. */
    private void choices(LinearLayout card, String[] names, int across, int now, Choose on) {
        TextView[] all = new TextView[names.length];
        LinearLayout row = null;
        for (int i = 0; i < names.length; i++) {
            if (i % across == 0) {
                row = new LinearLayout(this);
                card.addView(row, size(-1, dp(46), 8));
            }
            TextView t = label(names[i], 14.5f, TEXT);
            t.setGravity(Gravity.CENTER);
            t.setSingleLine(true);
            LinearLayout.LayoutParams l = new LinearLayout.LayoutParams(0, -1, 1);
            l.setMarginEnd(i % across == across - 1 ? 0 : dp(8));
            row.addView(t, l);
            all[i] = t;
            int at = i;
            t.setOnClickListener(v -> {
                on.at(at);
                paint(all, at);
            });
        }
        // Keep the width of the others in a row that is not full.
        for (int i = names.length; i % across != 0; i++) {
            row.addView(new View(this), new LinearLayout.LayoutParams(0, -1, 1));
        }
        paint(all, now);
    }

    private void paint(TextView[] all, int now) {
        for (int i = 0; i < all.length; i++) {
            all[i].setBackground(i == now ? glass(accent, accent, 12) : glass(0x1EFFFFFF, 0x0CFFFFFF, 12));
            all[i].setTextColor(i == now ? 0xFFFFFFFF : TEXT);
            all[i].setSelected(i == now);
        }
    }
}
