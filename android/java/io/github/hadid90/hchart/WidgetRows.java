package io.github.hadid90.hchart;

import android.appwidget.AppWidgetManager;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.view.View;
import android.widget.RemoteViews;
import android.widget.RemoteViewsService;
import java.io.File;
import org.json.JSONArray;
import org.json.JSONObject;

/** Fills the rows of the widget. */
public class WidgetRows extends RemoteViewsService {
    @Override
    public RemoteViewsFactory onGetViewFactory(Intent i) {
        return new Rows(getApplicationContext(), i.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, 0));
    }

    private static class Rows implements RemoteViewsFactory {
        private static final int SIZE = 96;
        private final Context c;
        private final int id;
        private JSONArray items = new JSONArray();
        private JSONObject about = new JSONObject();
        private String list = "";
        private boolean dark = true;
        private int up;
        private int down;

        Rows(Context c, int id) {
            this.c = c;
            this.id = id;
        }

        @Override
        public void onCreate() {}

        @Override
        public void onDestroy() {}

        @Override
        public void onDataSetChanged() {
            JSONObject data = ListWidget.appData(c);
            JSONObject l = ListWidget.list(c, data, id);
            JSONArray all = l.optJSONArray("items");
            items = all == null ? new JSONArray() : all;
            list = l.optString("name");
            dark = ListWidget.dark(c, data, id);
            JSONObject s = data.optJSONObject("settings");
            up = ListWidget.color(s == null ? null : s.optJSONArray("up"), 0xFF26A69A);
            down = ListWidget.color(s == null ? null : s.optJSONArray("down"), 0xFFEF5350);
            try {
                ListWidget.load();
                SharedPreferences quotes = c.getSharedPreferences("quotes", Context.MODE_PRIVATE);
                for (int i = 0; i < items.length(); i++) {
                    JSONObject o = items.getJSONObject(i);
                    o.put("kind", new JSONObject(quotes.getString(o.optString("symbol"), "{}")).optString("kind"));
                }
                items = new JSONArray(ListWidget.arrange(items.toString(), ListWidget.prefs(c).getInt("group" + id, 0)));
                about = new JSONObject(ListWidget.describe(ListWidget.symbols(l).toString()));
            } catch (Exception | UnsatisfiedLinkError e) {
                about = new JSONObject();
            }
        }

        @Override
        public int getCount() {
            return items.length();
        }

        @Override
        public RemoteViews getViewAt(int i) {
            JSONObject item = items.optJSONObject(i);
            String symbol = item == null ? "" : item.optString("symbol");
            String name = item == null ? "" : item.optString("name");
            int text = dark ? 0xFFE6E9F0 : 0xFF181C26;
            int muted = dark ? 0xFF9EA2AE : 0xFF545A68;
            if (symbol.startsWith(ListWidget.SECTION)) {
                RemoteViews v = new RemoteViews(c.getPackageName(), R.layout.widget_section);
                v.setTextViewText(R.id.section, symbol.substring(ListWidget.SECTION.length()));
                v.setTextColor(R.id.section, muted);
                return v;
            }
            RemoteViews v = new RemoteViews(c.getPackageName(), R.layout.widget_row);
            JSONObject a = about.optJSONObject(symbol);
            v.setTextViewText(R.id.ticker, a == null ? symbol : a.optString("ticker", symbol));
            v.setTextColor(R.id.ticker, text);
            v.setTextViewText(R.id.name, name);
            v.setTextColor(R.id.name, muted);
            v.setTextColor(R.id.price, text);
            v.setImageViewBitmap(R.id.badge, badge(symbol, a));
            try {
                SharedPreferences p = c.getSharedPreferences("quotes", Context.MODE_PRIVATE);
                JSONObject q = new JSONObject(p.getString(symbol, "{}"));
                int way = q.optInt("way");
                int color = way > 0 ? up : way < 0 ? down : muted;
                v.setTextViewText(R.id.price, q.optString("price", "..."));
                v.setTextViewText(R.id.change, q.optString("change"));
                v.setTextColor(R.id.change, color);
                v.setInt(R.id.pill, "setColorFilter", color);
                v.setInt(R.id.pill, "setImageAlpha", 48);
                v.setViewVisibility(R.id.pill, q.has("change") ? View.VISIBLE : View.INVISIBLE);
            } catch (Exception e) {
                v.setTextViewText(R.id.price, "...");
            }
            v.setOnClickFillInIntent(R.id.row, new Intent().putExtra("symbol", symbol).putExtra("name", name).putExtra("list", list));
            return v;
        }

        /** The coin's logo, or a round badge with a letter as in the app. */
        private Bitmap badge(String symbol, JSONObject a) {
            Bitmap b = Bitmap.createBitmap(SIZE, SIZE, Bitmap.Config.ARGB_8888);
            Canvas k = new Canvas(b);
            Paint p = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
            float r = SIZE / 2f;
            File f = new File(ListWidget.logoFolder(c), symbol + ".png");
            Bitmap logo = f.length() > 0 ? BitmapFactory.decodeFile(f.getPath()) : null;
            if (logo != null) {
                p.setColor(0xFFF5F5F5);
                k.drawCircle(r, r, r, p);
                Path round = new Path();
                round.addCircle(r, r, r, Path.Direction.CW);
                k.clipPath(round);
                k.drawBitmap(logo, null, new RectF(0, 0, SIZE, SIZE), p);
                return b;
            }
            String letter = a == null ? "" : a.optString("letter");
            p.setColor(ListWidget.color(a == null ? null : a.optJSONArray("color"), Color.GRAY));
            k.drawCircle(r, r, r, p);
            p.setColor(Color.WHITE);
            p.setTextAlign(Paint.Align.CENTER);
            p.setTextSize(SIZE * (letter.length() > 1 ? 0.44f : 0.54f));
            k.drawText(letter, r, r - (p.ascent() + p.descent()) / 2, p);
            return b;
        }

        @Override
        public RemoteViews getLoadingView() {
            return null;
        }

        @Override
        public int getViewTypeCount() {
            return 2;
        }

        @Override
        public long getItemId(int i) {
            return i;
        }

        @Override
        public boolean hasStableIds() {
            return false;
        }
    }
}
