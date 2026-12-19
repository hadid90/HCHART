#!/bin/bash
# Walks through the app on a running emulator (1080 x 2400) and leaves pictures and the log in shots/.
mkdir -p shots
APP=io.github.hadid90.hchart
shot() { adb exec-out screencap -p > "shots/$1.png"; }
tap() { adb shell input tap "$1" "$2"; sleep "${3:-2}"; }
adb install -r test.apk
adb logcat -c
adb shell am start -W -n $APP/.MainActivity
sleep 25
shot 1-chart
tap 60 190          # drawing tools
tap 60 400          # trend line
adb shell input swipe 400 1300 800 900 600
sleep 1
shot 2-drawing
tap 400 2240 6      # watchlist
shot 3-watchlist
tap 890 190 3       # add a symbol
adb shell input text "apple"
sleep 4
shot 4-search
adb shell input keyevent KEYCODE_BACK
sleep 1
shot 5-after-back
adb shell am start -n $APP/.MainActivity
tap 670 2240 8      # market
shot 6-market
adb shell input swipe 500 1900 500 500 300
sleep 2
shot 7-market-lower
tap 940 2240 2      # settings
shot 8-settings
adb shell settings put system accelerometer_rotation 0
adb shell settings put system user_rotation 1
sleep 4
shot 9-sideways
adb shell settings put system user_rotation 0
sleep 3
adb shell input keyevent KEYCODE_HOME
sleep 2
adb shell am start -n $APP/.MainActivity
sleep 5
shot 10-back-again
adb shell pidof $APP > shots/pid.txt || echo "NOT RUNNING" > shots/pid.txt
cat shots/pid.txt
adb logcat -d > shots/log.txt
grep -E "FATAL|panicked|AndroidRuntime: |RustStdoutStderr|backtrace" shots/log.txt | head -40 || true
grep -q "NOT RUNNING" shots/pid.txt && exit 1 || exit 0
