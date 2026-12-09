# Proposal

## Why

Shift with the wheel did not scroll a long line sideways in the review inside the IDE. Chromium (JCEF in the IDE,
WebView2 on Windows) and macOS make the delta of Shift with the wheel horizontal themselves and keep Shift held. The
diff view read only the vertical delta while Shift was held, found it zero and did nothing. In JCEF on macOS a
horizontal trackpad swipe also comes with Shift held, so the trackpad did not scroll the line either.

## What Changes

- With Shift held, the diff view scrolls a side by the horizontal delta of the wheel when it has one. Otherwise it
  scrolls by the vertical delta, as before.
- Without Shift nothing changes: a gesture that is mostly vertical still does not move the lines.
