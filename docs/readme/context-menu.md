# Context menu

A right click on the terminal area opens a menu at the pointer. Its items come in groups, with a line between two groups.

| Group | Items | Shown |
| --- | --- | --- |
| Editing | Copy, Paste | Always |
| Link | Open Link, Copy Link | Only over a link, a URL, or a path that a click with Command on macOS, or Ctrl+Shift on Linux, would open |
| Commands | Copy Output, Filter Output…, Run Command Again | Always |
| Window | New Tab, Split Right, Split Below, Close Pane or Tab, Find…, Settings…, Command Palette… | Always |

An item other than the two link items runs the same action as its shortcut and its entry in the command palette, and shows that shortcut, so a `[keys]` table changes the hints. In a split tab, the right click gives the focus to the pane under the pointer, and the items act on that pane. The right click keeps the selection, so Copy copies what was selected before it. Open Link opens what a click with the link modifier would open, as [Links](links.md) explains, and Copy Link copies its URL or path to the clipboard. [Commands](commands.md) explains Copy Output, Filter Output, and Run Command Again. With `interface.language` set to `"ja"`, the items are in Japanese.

While the application of the tab, or of the pane under the pointer, has enabled mouse reporting, a right click goes to the application, and a right click with Shift held opens the menu. After Command+R on macOS, or Ctrl+Shift+R on Linux, stops mouse reporting for the tab, or for the pane with the focus, a right click opens the menu again, as [Selection](selection.md) explains.

On macOS, the menu is a native menu of the system and works like the other menus there. On Linux, Dartel draws the menu inside the window, and moves it to the left or up of the pointer where it would cross the right or the bottom edge. The pointer highlights an item and a click runs it. Up and Down move the highlight, and Enter runs the highlighted item. Escape, a click outside the menu, and a switch to another window close it. While the menu is open, typed keys and text go to it and not to the shell.
