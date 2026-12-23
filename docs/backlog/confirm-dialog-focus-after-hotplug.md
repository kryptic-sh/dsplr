# The confirm dialog misses the keyboard after a hotplug

2026-11-10

In headless sway 1.12, after an output is plugged in with the window open, the
main window keeps focus through the confirm of an edit to the new output, where
without a hotplug the dialog takes the keys. Enter and Esc still answer it in
the main window. Whether a dialog opened at all, and on which output, was not
looked into.
