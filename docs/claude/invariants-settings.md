# Invariants of Settings, Shortcuts, and the Menu

- The TOML file is parsed only by `dartel_config::read`, which
  `dartel_config::load` calls before it keeps the result. Start-up reads the
  state file through `Config::decode`. The settings window checks a shortcut
  and a typed color code through `Config::with`, which runs a one-key TOML
  document through the section functions of `from_toml`, so the window and a
  load reject the same shortcuts and colors with the same message.
- The state file is `DARTEL` and the byte 1, followed by one record for each
  setting of `Config`, one for each action, and one for each change of the
  settings window. A record is a little-endian `u16` id, a little-endian
  `u32` length, and that many bytes. A new setting takes the next unused id
  below 64 in the `id` module of `state.rs`, ids from 64 on hold what is not
  a setting, such as `CHANGE`, and an id is never given to another field,
  even after its own field is removed.
  `Config::decode` skips a record with an unknown id and the shortcut of an
  unknown action, so a file that a later Dartel kept still reads. A shortcut
  record holds the two bytes of the shortcut and the name of its action from
  `ACTION_NAMES`, so adding, removing, or reordering actions keeps the other
  shortcuts. `Config::decode` reads every shortcut record before it gives an
  action without one its upgrade shortcut, and an action whose shortcut is
  already held gets none, so the later of two actions with one shortcut loses
  it.
- A setting has two values. Its default in `Config::default` is what a fresh
  install without a state file gets. Its upgrade value in `Config::upgraded`
  is what a state file without its record gets, the layouts of 0.2.0 to 0.7.2
  included. `Config::decode` starts from `Config::upgraded` and keeps the
  upgrade value of a setting whose record it cannot read or whose value is
  out of range. A pull request that adds a setting or an action defines both
  values. A setting that turns on a new behavior has the behavior turned off
  as its upgrade value, so an upgrade from an earlier Dartel keeps behaving
  as before while a fresh install gets the behavior.
- A change to what the bytes of an existing record mean, such as another unit
  or another encoding of a value, or a renamed action, needs a migration on
  read in `Config::decode` that turns the earlier bytes into the new meaning,
  and a `dartel config migrate` subcommand that rewrites a kept file with it.
  The first change of that kind adds both.
- `Config::decode` still reads the layouts that 0.2.0 to 0.7.2 wrote, which
  start with `DARTEL`, the byte 0, and the byte `0x04`, `0x0b`, or `0x0d`,
  and rejects such a file whole when a value in it is out of range, as those
  versions did. `active` rewrites a file of those layouts as records at once,
  and leaves a file of records and a file it cannot read as they are. `keep`
  writes the state file to a temporary file in the same directory, syncs it,
  and renames it over the old one, so a crash leaves the old file or the new
  one and never part of one.
- `Config::from_toml` reports every error of a file. A section function
  records each problem in the `Report` through `Report::set` or
  `Report::fail` and goes on with the next entry, and never returns early,
  so a new check adds its error there with the line of its entry.
  `Config::with` keeps one error, the one of its one key.
- Warnings never stop a load, and they travel one way. Warnings found in the
  text, which carry a line, come in `Parsed::warnings` from
  `Config::from_toml`, `Config::with`, and `dartel_config::load`. Warnings
  about values, the contrast, the fonts, and the features, come from
  `Config::warnings(installed, features)` without a line, with the family
  names and the feature tags that `app::warnings` and `Model::check` read
  from the `Library`. `dartel config load`, the
  load prompt of a window, and the settings window each show
  `Parsed::warnings` and then `Config::warnings`, so a new warning goes in
  one of the two and reaches all three. A `Warning` holds a line and an
  `Issue`, the key and the values that its text names, and no text. The
  `Display` of `Warning` and `Issue` is the English line that
  `dartel config load` prints, and a window shows a warning in the language
  of `Config::language` through `Words::warning`, with its line, or
  `Words::issue`, without it. The English parts in `Words` give the same
  bytes as `Display`, which the tests of `words.rs` check, so a new kind of
  warning adds a variant to `Issue`, its sentence to `Display`, and its parts
  to `Words` in both languages. A color whose alpha is `FF` in either case
  gives no warning, because dropping that alpha changes nothing. The
  contrast thresholds 4.5:1 and 3:1 come from success criteria 1.4.3 and
  1.4.11 of WCAG 2.2, https://www.w3.org/TR/WCAG22/, and the ANSI colors are
  not checked.
- A letter, a digit, a symbol, `enter`, `tab`, `space`, `backspace`,
  `delete`, or `escape` in a shortcut needs `cmd`, `ctrl`, or `alt`, which
  `shortcut` of `from_toml.rs` checks with `Shortcut::typing`, and not
  `chord`, which reads the names of `dartel send --keys` too, because
  `View::shortcut` matches a shortcut while the held
  modifiers contain its modifiers and would otherwise take the key from
  typing. `default_shortcuts_of_both_platforms_are_accepted` loads the
  defaults of macOS and Linux, so a new default passes the rule on both.
- A rule that `from_toml` adds never makes `Config::decode` refuse a file
  that an earlier version kept. `Config::decode` reads an empty font family
  as the upgrade family and drops a repeated fallback name, in the records
  and in the released layouts alike, and keeps a shortcut without a modifier
  as it was.
- The settings window edits `Settings::draft` and hands it to `App` only when
  no control is being dragged. `App::adopt` keeps the state file and runs
  `App::apply`, the path of a load, so every window, the menu bar, and the
  settings window get the same `Config`. A string that a window shows goes in
  `Words` in both languages, warnings included, except error messages, which
  stay in English, and the titles of the macOS menus, which live in
  `menu.rs`.
- `Config::changes` records the keys that the settings window changed since
  the last load or save. Only `App::adopt` adds to it, through
  `Config::tracked` against `App::config`, so every other path that applies
  a `Config`, `App::apply`, `App::follow`, and the font size shortcuts, adds
  nothing. A load keeps the `Config` of the file, which has no changes, and a
  save keeps the config in use with none, so both clear the record in every
  running Dartel. When that keep fails after the TOML file was written,
  `dartel config save` prints a warning, notifies no reload socket, and
  exits with success. `Config::tracked` and `Config::dropped` compare the values
  of `Config::settings`, so a new setting is tracked without other changes.
  The load prompt reads the file with `dartel_config::read`, asks through
  `Ask::Load` while `Config::dropped` is not empty, and keeps nothing until
  Enter, and `dartel config load` never asks and prints a warning for each
  `Dropped` without changing its exit status.
- `App` holds a `Reload` from `App::new` until `App::finish`, or `App::exit`
  on macOS, drops it before the event loop exits. It owns
  `reload-PID.sock` in the directory of the state file, with mode 0600 in a
  directory of mode 0700, and dropping it connects to its own socket to wake
  the accept and then removes the file, as `Control` does. A connection
  carries no data. The `dartel-reload` thread closes it without reading and
  sends `Signal::Reload`, a variant without data, so `Signal` stays `Copy`.
  `App::follow` decodes the state file with `dartel_config::active` and runs
  `App::apply` only when the result differs from `App::config`. It writes the
  state file only when `active` rewrites a layout of an earlier version,
  which no writer that connects leaves. Every writer connects after the state file is
  kept, so a Dartel reads a complete file. `dartel config load` and
  `dartel config save` call `reload::notify`, and `App::adopt` and a load or
  a save from the prompt in `View::transfer` call `reload::announce`, each
  only after its keep succeeds, and `announce` runs `notify` on a
  `dartel-notify` thread, because a blocking connect waits on Linux while the
  backlog of a live socket is full and the UI thread never waits.
  `App::follow` and `App::apply` never connect, so a change that arrives
  through the socket goes no further and nothing passes back and forth
  between two Dartels. `notify` skips the socket of its own process, removes
  a `reload-*.sock` whose connection is refused, and ignores every other
  failure, so a load or a change never fails on a socket.
- `crates/app/dartel/skill/SKILL.md` is the Claude Code skill that the
  Export button of the settings window writes, embedded with `include_str!`.
  It has a line `"$DARTEL_BIN" NAME` for every subcommand that `USAGE` in
  `main.rs` names, and `text_names_every_subcommand_of_usage` in `skill.rs`
  fails without it, so a new subcommand adds its section to the skill in the
  same change. The button writes no setting, so it changes neither `Config`
  nor the state file.
- `Config::option_as_meta` is read only on macOS, in two places that must
  name the same Option keys: the `OptionAsAlt` that `view::attributes` gives
  a new window and `View::apply` sets again after a load, which makes winit
  drop the character that Option types, and `input::held`, which decides
  whether a key carries Meta. A key that one of them treats as Meta and the
  other does not sends ESC before an Option character, or a plain character
  without ESC. On Linux, Alt is Meta whatever the setting holds, the settings
  window builds no control for it, and its `Words` fields exist only on
  macOS.
- `Config::font_fallback` holds at most 16 different names of 1 to 255 bytes,
  because the state file stores the count and each length in one byte.
  `from_toml` rejects anything else, and `Config::decode` drops a repeated
  name and keeps the upgrade value for a record that holds anything else.
- `Config::font_features` holds at most 32 features with different tags of
  four ASCII letters or digits, which `FontFeature::new` checks. `from_toml`
  rejects anything else, and `Config::decode` drops a repeated tag and keeps
  the upgrade value for a record that holds anything else.
- `Config::arguments` holds at most 32 arguments of 0 to 255 bytes, because
  the state file stores the count and each length in one byte, with the same
  checks as the fallback names in `from_toml` and `Config::decode`. The
  settings window applies the list through `Config::with_items`, never
  through `Config::with`, which splits a list at commas and drops empty
  names. `Session::spawn` never fails for a program that cannot start:
  `Pty::begin` leaves the message to the helper in the PTY, so the error
  reaches the tab as the exit of a shell and the UI thread never handles it.
- On macOS, `App::resumed` installs the menu bar of `menu::Bar`, and
  `Bar::bind` gives each item the shortcut of its action from `Config::keys`,
  again after every load. A menu item sends `Signal::Menu` through the event
  loop proxy, and `App::command` runs `View::perform` on the focused window,
  the same function a key press reaches through `View::shortcut`. Quit Dartel
  is the one item without an action. Its id is `quit`, it sends
  `Signal::Quit`, and its Command+Q stays outside `Config::keys`. A key that
  matches a menu item never reaches `View::key`. `App::about_to_wait` sets the
  check mark of Allow Mouse Reporting from the pane with the focus in the
  active tab of the focused window, and `Bar::check` touches the menu only
  when the mark changes.
- On macOS, `App::secure` is the one owner of Secure Input. `Secure::wanted`
  is the choice of `Action::SecureInput`, and `Secure::follow` calls
  `EnableSecureEventInput` or `DisableSecureEventInput` only when the held
  state must change, so every enable is matched by one disable.
  `App::about_to_wait` runs `App::guard`, which holds Secure Input while a
  terminal window or the settings window has the focus and lets it go while
  none has, as Apple's TN2150 asks. A failed enable clears the choice, and
  `Bar::mark` sets the check mark right after the action, because muda flips
  the mark of a clicked `CheckMenuItem` itself. `App::exit` and `App::finish`
  release it before the event loop exits, and dropping a `Secure` releases it
  too. `View::perform` sends `Request::SecureInput` and keeps no state. On
  Linux the arm does nothing, and `Action::supported` keeps the action out of
  the command palette and the shortcuts of the settings window.
- `Config::keys` holds parsed shortcuts, and no key event parses text. An
  `Action` has an entry in `ACTION_NAMES`, `Action::ALL`, and `DEFAULT_KEYS`
  at the same index, an arm in `View::perform`, an item in `menu.rs`, whose id
  is the name of the action, and a label at the same index in
  `Words::actions` of both languages. Adding one adds a shortcut record to the
  state file, and the command palette lists it without other changes. No two
  actions share a shortcut after a load or a decode.
- The command palette and the context menu run an action through
  `View::perform`, never through a separate path, so the palette, the context
  menu, the shortcut, and the menu item of an action do the same thing. The
  context menu lists the actions of the `EDITING`, `COMMANDS`, and `SCREEN`
  groups in `context_menu.rs`, so a new action appears there only when one of
  them names it. The ids of its macOS items start with `context-`, which no
  action name does, so the handler of the menu bar tells them apart.
