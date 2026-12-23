# Finger travel against the mouse's slops (2026-12-23)

Rig: one person's finger on one phone, a page in its browser that reads pointer events, lengths in
logical pixels. 50 deliberate taps on a 132 × 44 button, then 20 double taps on it. The travel is
the distance from the press to the lift, and for a double tap the distance between the two presses.

| | count | past the mouse's slop | largest |
| --- | --: | --: | --: |
| taps, against `DRAG_THRESHOLD` = 4 | 50 | 2 (8.81 and 12.57) | 12.57 |
| double taps, against `DOUBLE_CLICK_RADIUS` = 5 | 20 | 12 | 14.17 |

- The median distance between the presses of a double tap is 7.3, and the two presses are 166 to
  234 ms apart, well inside `DOUBLE_CLICK_INTERVAL`: distance alone loses 12 of the 20.
- The tap count is a lower bound: 48 of the 50 read exactly 0 and none lies between 0 and 8.81, so
  the phone reports no small travel. A desktop touchscreen that reports it may pass 4 more often.
- Flutter's [`kTouchSlop`](https://api.flutter.dev/flutter/gestures/kTouchSlop-constant.html), 18,
  and [`kDoubleTapSlop`](https://api.flutter.dev/flutter/gestures/kDoubleTapSlop-constant.html),
  100, hold every tap and double tap of the run.
