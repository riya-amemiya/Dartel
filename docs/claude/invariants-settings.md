# Invariants of Settings, Shortcuts, and the Menu

- The TOML file is parsed only by `dartel_config::load`. Start-up reads the
  state file through `Config::decode`. The settings window checks a shortcut
  and a typed color code through `Config::with`, which runs a one-key TOML
  document through the section functions of `from_toml`, so the window and a
  load reject the same shortcuts and colors with the same message. A change
  to the fields of `Config` changes the layout of the state file, so change
  the last byte of `MAGIC` with it.
- The settings window edits `Settings::draft` and hands it to `App` only when
  no control is being dragged. `App::adopt` keeps the state file and runs
  `App::apply`, the path of a load, so every window, the menu bar, and the
  settings window get the same `Config`. A string that a window shows goes in
  `Words` in both languages, except error messages, which stay in English,
  and the titles of the macOS menus, which live in `menu.rs`. `Form::draw`
  drains the texture deltas of egui on every path, because egui panics on a
  dropped delta that still holds entries.
- `App` holds a `Reload` from `App::new` until `App::finish`, or `App::exit`
  on macOS, drops it before the event loop exits. It owns
  `reload-PID.sock` in the directory of the state file, with mode 0600 in a
  directory of mode 0700, and dropping it connects to its own socket to wake
  the accept and then removes the file, as `Control` does. A connection
  carries no data. The `dartel-reload` thread closes it without reading and
  sends `Signal::Reload`, a variant without data, so `Signal` stays `Copy`.
  `App::follow` decodes the state file with `dartel_config::active` and runs
  `App::apply` only when the result differs from `App::config`, and it never
  writes the state file. Only `dartel config load` connects, after
  `dartel_config::load` has kept the file, so a Dartel reads a complete file.
  `App::adopt` and a load in a window set `App::config` to what they keep, so
  a connection that arrives later applies nothing again and nothing loops.
  The subcommand removes a `reload-*.sock` whose connection is refused and
  ignores every other failure, so a load never fails on a socket.
- `crates/app/dartel/skill/SKILL.md` is the Claude Code skill that the
  Export button of the settings window writes, embedded with `include_str!`.
  It has a line `"$DARTEL_BIN" NAME` for every subcommand that `USAGE` in
  `main.rs` names, and `text_names_every_subcommand_of_usage` in `skill.rs`
  fails without it, so a new subcommand adds its section to the skill in the
  same change. The button writes no setting, so it changes neither `Config`
  nor `MAGIC`.
- `Config::font_fallback` holds at most 16 names of 1 to 255 bytes, because
  the state file stores the count and each length in one byte. `from_toml`
  and `decode` reject anything else.
- On macOS, `App::resumed` installs the menu bar of `menu::Bar`, and
  `Bar::bind` gives each item the shortcut of its action from `Config::keys`,
  again after every load. A menu item sends `Signal::Menu` through the event
  loop proxy, and `App::command` runs `View::perform` on the focused window,
  the same function a key press reaches through `View::shortcut`. Quit Dartel
  is the one item without an action. Its id is `quit`, it sends
  `Signal::Quit`, and its Command+Q stays outside `Config::keys`. A key that
  matches a menu item never reaches `View::key`. `App::about_to_wait` sets the
  check mark of Allow Mouse Reporting from the active tab of the focused
  window, and `Bar::check` touches the menu only when the mark changes.
- `Config::keys` holds parsed shortcuts, and no key event parses text. An
  `Action` has an entry in `ACTION_NAMES`, `Action::ALL`, and `DEFAULT_KEYS`
  at the same index, an arm in `View::perform`, an item in `menu.rs`, whose id
  is the name of the action, and a label at the same index in
  `Words::actions` of both languages. Adding one changes the layout of the
  state file, and the command palette lists it without other changes. No two
  actions share a shortcut after a load or a decode.
- The command palette runs an action through `View::perform`, never through a
  separate path, so the palette, the shortcut, and the menu item of an action
  do the same thing.
