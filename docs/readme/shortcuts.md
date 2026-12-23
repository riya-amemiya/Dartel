# Shortcuts

| Action | macOS | Linux | Name in `[keys]` |
| --- | --- | --- | --- |
| Paste | Command+V | Ctrl+Shift+V | `paste` |
| Copy the selection | Command+C | Ctrl+Shift+C | `copy` |
| Copy the output of a command | Command+O | Ctrl+Shift+O | `copy-output` |
| List the output lines of a command that contain a text | None | None | `filter-output` |
| Run a command again | None | None | `rerun-command` |
| Enter or leave copy mode | Command+Shift+X | Ctrl+Shift+X | `copy-mode` |
| Search scrollback | Command+F | Ctrl+Shift+F | `search` |
| Scroll to the previous or the next prompt | Command+Up, Command+Down | Ctrl+Shift+Up, Ctrl+Shift+Down | `previous-prompt`, `next-prompt` |
| Open a tab | Command+T | Ctrl+Shift+T | `new-tab` |
| Close the pane with the focus, or the tab when it has one pane | Command+W | Ctrl+Shift+W | `close-tab` |
| Split the pane with the focus to the right or below | Command+D, Command+Shift+D | Ctrl+Shift+D, Ctrl+Shift+E | `split-right`, `split-below` |
| Give the focus to the pane on the left, on the right, above, or below | Command+Option+arrow key | Ctrl+Shift+Alt+arrow key | `focus-left`, `focus-right`, `focus-up`, `focus-down` |
| Enlarge the pane with the focus to the whole tab, or show every pane again | Command+Shift+Enter | Ctrl+Shift+Enter | `enlarge-pane` |
| Make the panes of the tab equal in size | Control+Command++ | Super+Ctrl+Shift++ | `equalize-panes` |
| Move the border beside the pane with the focus to the left, to the right, up, or down | Control+Command+arrow key | Super+Ctrl+Shift+arrow key | `border-left`, `border-right`, `border-up`, `border-down` |
| Swap the pane with the focus with the one on the left, on the right, above, or below | Command+Shift+Option+arrow key | Super+Ctrl+Shift+Alt+arrow key | `swap-left`, `swap-right`, `swap-up`, `swap-down` |
| Move the pane with the focus to a new tab, to the previous tab, or to the next tab | None | None | `pane-to-new-tab`, `pane-to-previous-tab`, `pane-to-next-tab` |
| Open a window | Command+N | Ctrl+Shift+N | `new-window` |
| Make the window fill its screen without a border, or return it to its size | Control+Command+F | Ctrl+Shift+F11 | `fullscreen` |
| Select the previous or the next tab, wrapping around at the ends | Command+Left, Command+Right | Ctrl+Shift+Left, Ctrl+Shift+Right | `previous-tab`, `next-tab` |
| Select one of the first nine tabs | Command+1 to Command+9 | Ctrl+Shift+1 to Ctrl+Shift+9 | `tab-1` to `tab-9` |
| Make the font larger or smaller | Command+=, Command+- | Ctrl+Shift+=, Ctrl+Shift+- | `zoom-in`, `zoom-out` |
| Return to the font size of the settings | Command+0 | Ctrl+Shift+0 | `zoom-reset` |
| Save the settings to a file | Command+S | Ctrl+Shift+S | `save-settings` |
| Load the settings from a file | Command+L | Ctrl+Shift+L | `load-settings` |
| Scroll one page | Shift+PageUp, Shift+PageDown | Shift+PageUp, Shift+PageDown | `page-up`, `page-down` |
| Stop or resume passing the mouse to the application of the tab, or of the pane with the focus in a split tab | Command+R | Ctrl+Shift+R | `mouse-reporting` |
| Open the settings window | Command+, | Ctrl+Shift+, | `settings` |
| Open or close the command palette | Command+Shift+P | Ctrl+Shift+P | `command-palette` |
| Turn Secure Keyboard Entry on or off, on macOS only | None | None | `secure-input` |
| Start or stop the host of the [remote mode](remote.md), as `dartel serve` and `dartel serve stop` do | None | None | `start-host`, `stop-host` |
| Open the link, URL, or path under the pointer | Command+click | Ctrl+Shift+click | |
| Select a rectangle | Option+drag | Alt+drag | |
| Extend the selection to the pointer | Shift+click | Shift+click | |
| Scroll to a part of the scrollback while the view is scrolled back | Drag of the bar at the right edge | Drag of the bar at the right edge | |
| Paste the primary selection | None | Middle click | |

The `[keys]` table of the [settings](settings.md) changes the keyboard shortcuts, one entry per name in the last column. A value is modifiers and one key joined with `+`, such as `"cmd+shift+c"`, and `""` leaves the action without a shortcut.

- The modifiers are `cmd`, `ctrl`, `shift`, and `alt`. `cmd` is Command on macOS and the Super key on Linux, and `alt` is Option on macOS.
- The key is one letter, one digit, one ASCII symbol, or one of `up`, `down`, `left`, `right`, `pageup`, `pagedown`, `home`, `end`, `enter`, `tab`, `escape`, `space`, `backspace`, `delete`, `insert`, and `f1` to `f12`. The `+` key is written `"cmd++"`. Case does not matter.
- A letter, a digit, a symbol, `enter`, `tab`, `space`, `backspace`, `delete`, and `escape` need `cmd`, `ctrl`, or `alt`, because without one the shortcut would take the key from typing, and `shift` alone types too. The other named keys need no modifier, such as `shift+pageup` or `f5`.
- An unknown modifier or key name that is close to a known one is reported with the closest name, such as ``not `crtl`, did you mean `ctrl`?``.
- A shortcut applies while all of its modifiers are held, and other modifiers may be held too. When two shortcuts apply, the one with more modifiers wins.
- A letter is compared with the character the key types, ignoring case. A digit or a symbol matches the key that carries it on a US layout. A symbol that needs Shift on a US layout, such as `+`, also matches any key that types it. A named key is compared with the key the layout reports.
- Two actions with the same shortcut stop the load with the line number and both names. Every rejected shortcut of the file is reported in one load.

The default of `zoom-in` is written `cmd++` on macOS and `ctrl+shift++` on Linux. It matches the key that carries `=` and `+` on a US layout, and any key that types `+`. A key pressed with Command on macOS, or with Super on Linux, never reaches the shell, even when no shortcut uses it.

The command palette lists every action of the table above by its menu name with its shortcut, except the palette itself, and except `secure-input` on Linux, where it does nothing. Typing narrows the list to the actions whose name contains every typed word, ignoring case, and the name in the `[keys]` table counts too, so `zoom` finds Bigger and `new-tab` works in Japanese. Up and Down move the selection, Enter runs the selected action, and Escape closes the palette. The five actions run last from the palette come first, the most recent at the top, then the other actions that ran from it, the most used first, and then the rest in the order of the table. The record is kept in `palette.txt` next to the state file, so the order stays across starts.

A search starts at the newest lines, so the first match it shows is the last one of the output, and the view stays where it is when that match is on the screen. While the search prompt is open, Enter moves to the previous match, Shift+Enter moves to the next match, and Escape closes the prompt. Enter on the oldest match moves to the newest one, and Shift+Enter on the newest match to the oldest one. The prompt shows the number of the current match and the number of matches found. A search stops after 10,000 matches and shows a `+` after that number, and Enter past the oldest of them finds the ones before it. The Paste shortcut and Paste in the Edit menu add the text of the clipboard to the end of the query instead of sending it to the shell, without its line breaks, tabs, and other control characters, and a middle click on Linux adds the primary selection the same way. Outside the search prompt, a paste of text with a newline or another control character other than the tab character into a tab without bracketed paste asks first while `paste.confirm` is on, and a paste while that question shows is dropped, as [Settings](settings.md) describes. Keys typed right after a paste reach the shell after the pasted text, also when the program that owns the clipboard takes long to hand it over. When that program stays silent for 5 seconds, the paste is dropped and the keys go on alone. A query is a regex, and it is matched as plain text when it does not compile. Matching ignores case unless the query contains an uppercase letter.

Copy mode selects text with the keyboard. It starts with a caret on the cursor, or at the start of the last line of the screen when the cursor is below the view, and the caret is drawn like the current search match. h, j, k, l and the arrow keys move it by one cell or one row, 0 and $ go to the first column and to the last occupied cell of the row, w and b go to the start of the next and the previous word, g and G go to the first column of the first line of the scrollback and of the last line of the screen, Ctrl+U and Ctrl+D move half a screen, and PageUp and PageDown a whole screen. The caret skips the second half of a wide character, and the view scrolls to keep it on the screen. v starts a selection from the caret to the caret, V one of whole lines with the rows they wrap onto, and Ctrl+V a rectangle. The same key again drops the selection, and another of the three keys keeps its start and changes its kind. y or Enter copies the selection, on Linux to the primary selection as well, and leaves, and Escape, q, or the shortcut leaves without copying. Every way out clears the selection and returns the view to the bottom. While copy mode is open, output does not move the view, nothing typed reaches the shell, and the wheel still scrolls the view.

A font size shortcut changes the size of every open window by one point within the range of the settings, 4 to 96, and a window opened afterwards opens at that size. The size that the shortcuts set is never kept. The settings window shows `font.size` of the settings, a save writes that value, and the next start uses it again. `zoom-reset` sets every window back to `font.size`.
