#!/bin/bash
# Walks through the app on a running emulator (1080 x 2400) and leaves pictures and the log in shots/.
mkdir -p shots
APP=io.github.hadid90.hchart
shot() { adb exec-out screencap -p > "shots/$1.png"; }
# Taps something in Android's own screens by its text.
tap_text() {
  adb shell uiautomator dump /sdcard/ui.xml > /dev/null
  adb shell cat /sdcard/ui.xml > shots/ui.xml
  at=$(grep -oiE "(text|content-desc)=\"$1\"[^>]*bounds=\"[^\"]*\"" shots/ui.xml | tail -1 | grep -oE '[0-9]+,[0-9]+' | tr ',\n' '  ')
  echo "$1: $at"
  [ -n "$at" ] && set -- $at && tap $((($1 + $3) / 2)) $((($2 + $4) / 2)) 3
}
# Holds a finger down.
hold() { adb shell input swipe "$1" "$2" "$1" "$2" 900; sleep 2; }
# Puts the words on the screen into the public notes of the run.
say() {
  adb shell rm -f /sdcard/ui.xml
  adb shell uiautomator dump /sdcard/ui.xml > shots/dump.txt 2>&1 || cat shots/dump.txt
  adb shell cat /sdcard/ui.xml > "shots/$1.xml"
  words=$(grep -oE ' text="[^"]+"' "shots/$1.xml" | sed 's/^ text="//; s/"$//' | tr '\n' '|')
  echo "::notice title=$1::${words:-nothing, $(tr '\n' ' ' < shots/dump.txt)}"
}
# Remembers whether the keyboard is up.
KEYS=""
keys() {
  sleep 1
  KEYS="$KEYS $1=$(adb shell dumpsys input_method | grep -oE 'mInputShown=(true|false)' | head -1 | cut -d= -f2)"
}
back() { adb shell input keyevent KEYCODE_BACK; sleep "${1:-1}"; }
# Taps something measured from the top, for a status bar of 63 pixels. Emulators differ in that.
top() { tap "$1" $(($2 + DOWN)) "${3:-2}"; }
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
BAR=$(adb shell dumpsys window | grep -oE 'type=statusBars[^]]*\]\[[0-9]+,[0-9]+\]' | head -1 | grep -oE '[0-9]+\]$' | tr -d ']')
DOWN=$((${BAR:-128} - 63))
echo "::notice title=status bar::$BAR"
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
shot 1-lists
hold 400 $((682 + DOWN))        # Ethereum, the second asset under Crypto
shot 1-hold
adb shell input keyevent KEYCODE_BACK
sleep 1
top 880 141 4       # add an asset, with the keyboard up
adb shell input text "rate"
sleep 5
shot 1-search
keys opened
back                # puts the keyboard away
keys put-away
top 400 275         # the field again
keys tapped-again
adb shell input keyevent KEYCODE_HOME
sleep 2
adb shell am start -n $APP/.MainActivity
sleep 3
keys back-in-app
shot 1-keyboard
back
back
adb shell am start -n $APP/.MainActivity
sleep 2
top 332 259         # new list
keys new-list
shot 1-name
back
back
adb shell am start -n $APP/.MainActivity
sleep 2
echo "::notice title=keyboard::$KEYS"
shot 1-lists-again
top 400 682 8       # Ethereum
shot 1-chart
top 800 130         # drawing tools
top 82 487          # trend line
adb shell input swipe 400 1300 800 900 600
sleep 1
top 82 826          # horizontal line
tap 700 1800 1
shot 2-drawing
top 82 1502         # text
tap 500 700 2
adb shell input text "Hello"
sleep 1
shot 2-text
tap 800 1000 2
shot 2-text-done
top 82 1615 1       # measure
adb shell input swipe 400 1300 800 900 600
sleep 1
shot 2-measure
tap 500 1700 1
top 905 130 2       # indicators
shot 3-indicators
top 400 271 4       # the first one
top 200 410 3       # its name on the chart
shot 3-indicator
adb shell input keyevent KEYCODE_BACK
sleep 1
top 1010 130 2      # everything else
shot 3-more
adb shell input keyevent KEYCODE_BACK
sleep 1
tap 674 2196 9      # market
shot 4-market
adb shell input swipe 500 1900 500 500 300
sleep 2
shot 4-market-more
top 342 222 3       # news
shot 4-news
adb shell input keyevent KEYCODE_BACK
sleep 1
# A second list, as if made in the app.
adb shell am force-stop $APP
F=/data/data/$APP/files/HChart-settings.json
adb shell cat $F > settings.json
python3 - <<'PY'
import json
d = json.load(open("settings.json"))
names = [("AAPL", "Apple"), ("NVDA", "NVIDIA"), ("###Saudi", "Saudi"), ("2222.SR", "Saudi Aramco"), ("GC=F", "Gold"), ("SOL-USD", "Solana")]
d["lists"].append({"name": "Stocks", "items": [{"symbol": s, "name": n} for s, n in names], "closed": []})
json.dump(d, open("settings.json", "w"))
PY
adb push settings.json /data/local/tmp/s.json
adb shell "cat /data/local/tmp/s.json > $F"
adb shell am start -W -n $APP/.MainActivity
sleep 8
tap 945 2196 2      # settings
shot 5-settings
adb shell input swipe 500 1500 500 700 300
sleep 2
shot 5-settings-more
for try in 1 2 3; do
  top 278 $((1207 + (try - 1) * 30 * (try * 2 - 5))) 6    # add the widget
  shot 6-pin
  say "pin-$try"
  grep -qiE 'text="Add (automatically|to home screen)"' "shots/pin-$try.xml" && break
done
tap_text "Add (automatically|to home screen)"
sleep 3
echo "::notice title=widgets::$(adb shell dumpsys appwidget | grep -iE 'hchart' | head -12 | tr -s ' ' | tr '\n' '|')"
adb shell input keyevent KEYCODE_HOME
sleep 12
shot 6-widget
say widget
tap_text "Widget settings"
shot 6-setup
say setup
tap_text Stocks
tap_text "1 minute"
adb shell input swipe 500 1700 500 700 300
sleep 1
shot 6-setup-more
tap_text Done
sleep 8
shot 6-widget-stocks
say widget-own-sections
tap_text "Widget settings"
tap_text "Asset type"
adb shell input swipe 500 1700 500 700 300
sleep 1
tap_text Done
sleep 8
shot 6-widget-types
say widget-by-type
adb shell cmd uimode night yes
sleep 2
tap_text "Update now"
sleep 6
shot 6-widget-dark
adb shell am kill $APP
adb shell dumpsys alarm | grep -A3 "hchart" > shots/alarms.txt
sleep 100
shot 6-widget-later
tap_text NVDA
sleep 6
shot 6-from-widget
adb shell input keyevent KEYCODE_BACK
sleep 1
adb shell settings put system accelerometer_rotation 0
adb shell settings put system user_rotation 1
sleep 4
shot sideways
adb shell settings put system user_rotation 0
sleep 3
shot 8-upright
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
[ "$KEYS" = " opened=true put-away=false tapped-again=true back-in-app=true new-list=true" ] || { echo "::error::The keyboard does not come up:$KEYS"; exit 1; }
grep -qi 'text="Crypto"' shots/widget.xml || { grep -iE "hchart|launcher" shots/log.txt | grep -E " [EW] " | tail -8 | cut -c1-300 | sed 's/^/::warning title=log::/'; echo "::error::The widget has no groups"; exit 1; }
