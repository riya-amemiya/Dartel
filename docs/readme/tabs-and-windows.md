# Tabs and windows

## Tabs

A new tab starts a login shell in the directory of the active tab when its shell reported one with OSC 7, and in the home directory otherwise. The tab bar appears while two or more tabs are open, and its tabs share the whole width of the window, so two tabs take half of it each and every new tab makes them all narrower. A click on a tab selects it. Holding the left button on a tab for half a second picks the tab up, and the pointer turns into a closed hand. While the button stays down, the tab moves to the place of the tab under the pointer, or to the last place when the pointer is past the right edge of the window, and releasing the button puts it down and brings the arrow back. A pointer that moved before the half second ended keeps the press, so the tab jumps to the place under the pointer when the half second ends, and a shorter press only selects the tab. The number of a tab follows its place, so the shortcut with a digit selects the tab that is in that place now. A tab closes when its shell exits or on the close shortcut, and the window closes with its last tab. While a command runs in the foreground of the tab, the close shortcut, Close Tab in the Shell menu, and the command palette first ask at the bottom of the window, where Enter closes the tab and Escape keeps it. A command counts while the foreground process group of the terminal is not the shell, so this needs no shell integration, and a program such as `vim` or `ssh` counts too. Closing a tab in any way, `dartel close` and closing its window included, kills the process group in the foreground with `SIGKILL`, so a command that ignores `SIGHUP` ends too, and then hangs up the shell. A tab shows its number and the title that the shell set. A title set with `dartel title` through the [control socket](control-socket.md) wins over the title of the shell until it is cleared.

A dot at the right end of a tab shows its state, in a color of the palette. A dot in `colors.normal.yellow` means that the tab rang the bell, or that its application sent a notification with `OSC 9 ; message` or `OSC 777 ; notify ; title ; body`, while the tab was in the background or its window did not have the focus. The dot clears when the tab is selected in a window that has the focus. A dot in `colors.normal.blue` means that a command runs in the tab, from its `OSC 133 ; C` to the next `OSC 133 ; D` or `OSC 133 ; A`, so it needs [shell integration](shell-integration.md). A tab without a dot is idle. `OSC 9 ; 4`, which reports progress, is not a notification. A bell or a notification in a window without the focus also asks the system for attention, which bounces the Dock icon once on macOS.

A program reports its progress with `OSC 9 ; 4 ; state ; value`, where the value is a percentage from 0 to 100. Dartel draws it as a thin line along the bottom of the tab in the tab bar, or along the top of the window while the window has one tab, over a faint track of the full width.

| State | Meaning | Line |
| --- | --- | --- |
| `0` or none | No progress | Removed |
| `1` | Progress | The value in `colors.normal.blue` |
| `2` | Error | The value in `colors.normal.red`, and the previous value when the value is left out |
| `3` | Progress without a value | The full width in a faint `colors.normal.blue` |
| `4` | Paused | The value in `colors.normal.yellow`, and the previous value when the value is left out |

The line goes away when the program sends state `0`, when the shell starts the next prompt with `OSC 133 ; A`, and after 15 seconds without an `OSC 9 ; 4`, so a program that stops without removing it leaves no line behind. A program keeps the line by sending its progress again within 15 seconds.

## Windows

A new window starts a login shell in the directory of the active tab of the window the shortcut was pressed in, by the same rule as a new tab. It opens with the `window.columns` and `window.lines` of the settings. Each window has its own tabs, selection, search, prompts, notices, and font size. Closing a window ends the shells of all its tabs as closing each tab would, and Dartel exits when the last window closes. While a command runs in the foreground of any tab of the window, the active tab or another one, closing the window first asks at the bottom of the window, where Enter closes the window and Escape keeps it. On macOS, Quit Dartel in the Dartel menu and Command+Q ask the same way while a command runs in any tab of any window, at the bottom of the window in front, and Enter quits.
