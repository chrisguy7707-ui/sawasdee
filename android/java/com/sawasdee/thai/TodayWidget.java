package com.sawasdee.thai;

import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.widget.RemoteViews;

import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;

/**
 * Home-screen widget: how many words and sentences are due and the study streak. The app saves the
 * numbers (push) after each lesson and when it opens; the widget re-draws from them every 30 minutes,
 * so after midnight it says the day's study is still to do. Tapping it opens the app.
 * Resource ids are looked up by name because this build does not generate an R class.
 */
public class TodayWidget extends AppWidgetProvider {
    private static final String PREFS = "today_widget";

    @Override
    public void onUpdate(Context ctx, AppWidgetManager mgr, int[] ids) {
        RemoteViews v = views(ctx);
        for (int id : ids) {
            mgr.updateAppWidget(id, v);
        }
    }

    private static String today() {
        return new SimpleDateFormat("yyyy-MM-dd", Locale.US).format(new Date());
    }

    private static int id(Context ctx, String name, String type) {
        return ctx.getResources().getIdentifier(name, type, ctx.getPackageName());
    }

    static RemoteViews views(Context ctx) {
        SharedPreferences p = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
        int due = p.getInt("due", 0);
        int streak = p.getInt("streak", 0);
        String last = p.getString("studied", "");
        boolean studied = today().equals(last);
        // the streak is still alive if the last study day was yesterday (or the app said so today)
        String yesterday = new SimpleDateFormat("yyyy-MM-dd", Locale.US).format(new Date(System.currentTimeMillis() - 86_400_000L));
        boolean alive = studied || yesterday.equals(last) || today().equals(p.getString("pushed", ""));
        if (!alive) {
            streak = 0;
        }
        RemoteViews v = new RemoteViews(ctx.getPackageName(), id(ctx, "widget_today", "layout"));
        String main = due > 0 ? "복습 " + due + "개" : (studied ? "복습 끝" : "오늘의 태국어");
        String sub;
        // short lines: a 2x1 widget is only about 160dp wide
        if (studied) {
            sub = streak > 0 ? "오늘 완료 · 연속 " + streak + "일" : "오늘 완료";
        } else {
            sub = streak > 0 ? "연속 " + streak + "일 · 오늘 아직" : "레슨 하나 해 봐요";
        }
        v.setTextViewText(id(ctx, "widget_main", "id"), main);
        v.setTextViewText(id(ctx, "widget_sub", "id"), sub);
        Intent open = new Intent(ctx, MainActivity.class);
        open.setFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        PendingIntent pi = PendingIntent.getActivity(ctx, 0, open, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        v.setOnClickPendingIntent(id(ctx, "widget_root", "id"), pi);
        return v;
    }

    /** Called from the app (Rust, through JNI): save the numbers and re-draw every placed widget. */
    public static void push(Context ctx, int due, int streak, boolean studiedToday) {
        SharedPreferences p = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
        SharedPreferences.Editor e = p.edit().putInt("due", due).putInt("streak", streak).putString("pushed", today());
        if (studiedToday) {
            e.putString("studied", today());
        }
        e.apply();
        try {
            AppWidgetManager mgr = AppWidgetManager.getInstance(ctx);
            int[] ids = mgr.getAppWidgetIds(new ComponentName(ctx, TodayWidget.class));
            if (ids != null && ids.length > 0) {
                RemoteViews v = views(ctx);
                for (int id : ids) {
                    mgr.updateAppWidget(id, v);
                }
            }
        } catch (Exception ignored) {
            // no widget host (some launchers): nothing to draw
        }
    }
}
