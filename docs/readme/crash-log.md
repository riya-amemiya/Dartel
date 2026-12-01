# Crash log

When a thread of the window panics, Dartel appends the panic message, its location, the thread name, and a backtrace to `$XDG_STATE_HOME/dartel/crash.log`, or `~/.local/state/dartel/crash.log` when the variable is unset. Each report starts with the version, the platform, and the Unix time. Attach the reports to a bug report.
