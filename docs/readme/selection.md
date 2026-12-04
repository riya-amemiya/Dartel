# Selection

Drag with the left button to select text. While a drag holds the pointer above or below the text, the view scrolls toward it every 50 ms by one line, plus one more for each full line height between the pointer and the text, and the selection follows. A double click selects a word, and a triple click selects a line together with the rows it wraps onto. Hold Shift when the application has enabled mouse reporting. The selection is drawn in `#264F78` behind the text. A right click keeps the selection and opens the [context menu](context-menu.md), whose Copy copies it.

Drag with Option held on macOS, or with Alt held on Linux, to select a rectangle. The modifier counts when the drag starts. The cells under the start and the end of the drag are opposite corners, and a wide character cut by the left or the right side is selected whole. The copy holds the selected part of each row, top to bottom, with a line break between rows, and leaves out the blank cells after the end of a row. While the application has enabled mouse reporting, hold Shift as well.

Press Command+Shift+X on macOS, or Ctrl+Shift+X on Linux, to select with the keyboard in copy mode. A caret starts on the cursor, keys like those of vi move it through the screen and the scrollback, v, V, and Ctrl+V select text, lines, or a rectangle, and y or Enter copies. The [shortcuts](shortcuts.md) list every key.

Instead of holding Shift, press Command+R on macOS, or Ctrl+Shift+R on Linux, to stop passing clicks, drags, and the wheel to the application of the tab, so a drag selects and a right click opens the context menu without Shift. The same shortcut passes them again, and a notice shows which state the tab is in. A new tab starts with mouse reporting on.
