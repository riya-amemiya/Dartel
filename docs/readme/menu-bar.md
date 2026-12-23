# Menu bar

On macOS, Dartel puts its actions in the menu bar, and an item acts on the window in front.

| Menu | Items |
| --- | --- |
| Dartel | About Dartel, Settings…, Secure Keyboard Entry, Services, Hide Dartel, Hide Others, Show All, Quit Dartel |
| Shell | New Window, New Tab, Split Right, Split Below, Close Pane or Tab, Run Command Again, Save Settings…, Load Settings…, Start Remote Host, Stop Remote Host |
| Edit | Copy, Paste, Copy Output, Filter Output…, Copy Mode, Find… |
| View | Command Palette…, Bigger, Smaller, Default Size, Allow Mouse Reporting, Previous Prompt, Next Prompt, Page Up, Page Down, Toggle Full Screen |
| Window | Minimize, Zoom, Select Pane on the Left, Select Pane on the Right, Select Pane Above, Select Pane Below, Enlarge or Restore Pane, Make Panes Equal, Move Border Left, Move Border Right, Move Border Up, Move Border Down, Swap with Pane on the Left, Swap with Pane on the Right, Swap with Pane Above, Swap with Pane Below, Move Pane to New Tab, Move Pane to Previous Tab, Move Pane to Next Tab, Previous Tab, Next Tab, Select Tab 1 to Select Tab 9, Bring All to Front |

Each item that runs an action shows the shortcut of that action, and a load of the settings updates them. A shortcut that matches an item runs through the menu, so it works while an input method is active. Allow Mouse Reporting carries a check mark while the active tab of the window in front, or its pane with the focus, passes the mouse to its application. Secure Keyboard Entry carries a check mark while it is on, as [Keyboard](keyboard.md) explains. With `interface.language` set to `"ja"`, the menus and items are in Japanese. While the settings window is in front, Copy and Paste act on its text fields and Close Pane or Tab closes it. Quit Dartel and Command+Q first ask while a command runs in any tab, as [Tabs and windows](tabs-and-windows.md) explains. Linux has no menu bar, and the shortcuts work the same.
