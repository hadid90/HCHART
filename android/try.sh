#!/bin/bash
# Walks through the app on a running emulator (1080 x 2400) and leaves pictures and the log in shots/.
mkdir -p shots
APP=io.github.hadid90.hchart
shot() { adb exec-out screencap -p > "shots/$1.png"; }
# Taps something in Android's own screens by its text.
tap_text() {
  adb shell uiautomator dump /sdcard/ui.xml > /dev/null
  adb shell cat /sdcard/ui.xml > shots/ui.xml
  at=$(grep -oiE "text=\"$1\"[^>]*bounds=\"[^\"]*\"" shots/ui.xml | head -1 | grep -oE '[0-9]+,[0-9]+' | tr ',\n' '  ')
  echo "$1: $at"
  [ -n "$at" ] && set -- $at && tap $((($1 + $3) / 2)) $((($2 + $4) / 2)) 3
}
tap() { adb shell input tap "$1" "$2"; sleep "${3:-2}"; }
adb root
adb wait-for-device
adb shell settings put global hide_error_dialogs 1
adb install -r test.apk
# A fresh phone is busy for a while; give it time so that it does not look like the app is slow.
for _ in $(seq 18); do
  load=$(adb shell cat /proc/loadavg | cut -d. -f1)
  echo "load $load"
  [ "$load" -lt 4 ] && break
  sleep 10
done
adb logcat -c
adb shell am start -W -n $APP/.MainActivity
for _ in $(seq 15); do
  adb logcat -d | grep -q "first frame" && break
  sleep 4
done
PID=$(adb shell pidof $APP)
adb shell debuggerd -b "$PID" > shots/threads.txt
adb shell top -b -n 1 -m 12 > shots/top.txt
sleep 10
shot 1-chart
tap 60 190          # drawing tools
tap 60 400          # trend line
adb shell input swipe 400 1300 800 900 600
sleep 1
shot 2-drawing
tap 60 643          # horizontal line
tap 700 1800 1
adb shell input swipe 650 1050 650 1250 600   # move the trend line
sleep 1
shot 2-moved
tap 60 1229         # text
tap 500 700 2
adb shell input text "Hello"
sleep 1
shot 2-text
tap 800 1500 1
shot 2-text-done
tap 60 1318 1       # measure
adb shell input swipe 400 1300 800 900 600
sleep 1
shot 2-measure
tap 500 1700 1
tap 400 2240 6      # watchlist
shot 3-watchlist
tap 945 181 3       # add a symbol
adb shell input text "apple"
sleep 4
shot 4-search
tap 300 752 2       # add the first result
adb shell input keyevent KEYCODE_BACK
sleep 1
adb shell input keyevent KEYCODE_BACK
sleep 1
shot 5-after-back
tap 670 2206 8      # market
shot 6-market
adb shell input swipe 500 1900 500 500 300
sleep 2
tap 940 2206 2      # settings
tap 161 1555 4      # export
shot 7-export
tap_text SAVE
shot 8-exported
tap 401 1555 4      # import
tap_text HChart-settings.json
shot 9-import
adb shell input keyevent KEYCODE_BACK
sleep 1
adb shell input keyevent KEYCODE_BACK   # from the market page to the chart
sleep 1
adb shell settings put system accelerometer_rotation 0
adb shell settings put system user_rotation 1
sleep 4
shot sideways
adb shell settings put system user_rotation 0
sleep 3
adb shell input keyevent KEYCODE_HOME
sleep 2
adb shell am start -n $APP/.MainActivity
sleep 4
shot 10-back-again
adb shell pidof $APP > shots/pid.txt || echo "NOT RUNNING" > shots/pid.txt
cat shots/pid.txt
adb logcat -d > shots/log.txt
grep -E "FATAL|panicked|AndroidRuntime: |RustStdoutStderr|backtrace" shots/log.txt | head -40 || true
grep -q "NOT RUNNING" shots/pid.txt && exit 1
grep "first frame" shots/log.txt
