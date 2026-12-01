# Commands

The marks of shell integration split the scrollback into commands, each a prompt, the command line, and its output. The command actions work on one command: the last command while the view is at the bottom, and otherwise the command whose prompt or output is on the first line of the screen, so the prompt shortcuts choose an older command.

- Copy Output copies the output of the command.
- Filter Output… opens the palette with the output lines of the command. Typing keeps the lines that contain every typed word, ignoring case, up to 1000 lines, and each line shows its number in the output. Enter scrolls the line to the middle of the screen and selects it.
- Run Command Again types the command line that the shell reported into the prompt and presses Enter, with bracketed paste when the shell asked for it. It does nothing while a command runs or a full-screen application is open, and shows a notice when the shell did not report the command line.

While the view is scrolled into the output of a command whose command line is above the screen, the first line of the screen shows that command line on a tinted band, so a long output keeps its command in sight.

Filter Output and Run Command Again have no default shortcut. Run them from the command palette or the menu, or give them a shortcut in the `[keys]` table.

Commands longer than 4096 bytes are not recorded. Erasing the screen forgets the commands on it, and a resize keeps them with their rows.
