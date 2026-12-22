# Crash log

When a thread of the window panics, Dartel appends the panic message, its location, the thread name, and a backtrace to `$XDG_STATE_HOME/dartel/crash.log`, or `~/.local/state/dartel/crash.log` when the variable is unset. Each report starts with the version, the platform, and the Unix time. Attach the reports to a bug report.

When the thread that reads the output of a tab, or of one pane of a split tab, panics, that tab or pane ends and stays open, and a line at the bottom of its text names the path of the crash log, as [Tabs and windows](tabs-and-windows.md) describes. The other panes, tabs, and windows keep running.
