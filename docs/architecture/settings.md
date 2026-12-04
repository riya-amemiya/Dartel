# Settings

`dartel-config` holds the settings. The TOML file is read only when the user
asks for it, and the result is kept in a binary state file that start-up
decodes without parsing text.

```mermaid
flowchart LR
    file["TOML file"] -- "load" --> parse["toml parse and Config from_toml"]
    parse --> state["State file, written by Config encode"]
    parse -- "load in a window" --> live["Every running window, through View apply"]
    state -- "start-up, Config decode" --> config["Config"]
    state -- "dartel config load connects to reload-PID.sock, App follow decodes" --> live
    config -- "save, Config to_toml" --> file
    config --> window["Settings window"]
    window -- "keep" --> state
    window --> live
```

- `Config::settings` parses the output of `Config::to_toml` and flattens it
  into one `Setting` per key in file order, with the value as the user types
  it: text without quotes, numbers as written, and the fallback fonts joined
  by commas. `Config::with` writes a TOML document of one table and one key
  from a typed value, in the form the key had in that output, and applies it
  to a copy of the `Config` through the same section functions that
  `Config::from_toml` uses. The settings window checks shortcuts with it.
- `dartel_config::keep` writes the state file, and both `load` and the
  settings window go through it. The settings window never writes the TOML
  file.
- `Config::language` is `[interface] language`, `"en"` or `"ja"`, and one byte
  of the state file after the shortcuts. `words::words` gives the strings of
  the settings window, the prompts, and the notices for it, and error
  messages stay in English.
- `Config::control` is `[control] enabled`, a boolean, and one byte of the
  state file after the language, `0` or `1`. `Config::settings` shows it as
  `true` or `false`, and `Config::with` accepts only those two words for it.
- `Config::clipboard_read` is `[clipboard] read`, a boolean, and one byte of
  the state file after the control byte, `0` or `1`. `Session::spawn` and
  `View::apply` pass it to `Term::set_clipboard_read`, so an OSC 52 query is
  recorded only while it is on.

- `parse` of `dartel-toml` is a single pass over the bytes of the input. Keys and
  unescaped strings borrow from the input. A table is a vector of entries in
  file order, and each entry records its line for error messages.
- The parser follows TOML 1.0 and reads tables, arrays of tables, dotted keys,
  inline tables, arrays, the four string forms, integers in four bases, floats,
  booleans, and date-times. A date-time is checked for its shape and the range
  of each field and is kept as text. Nesting is limited to 64 levels.
- The parser was run over the TOML 1.0 file list of toml-test, as packaged in
  `toml-test-data` 2.14.1. It accepts the 208 valid cases with the expected
  values and rejects the 501 invalid cases. The cases with invalid UTF-8 are
  rejected when the file is read as a string, before the parser runs. The
  corpus is not a dependency of this repository.
- `Config::from_toml` starts from the defaults and rejects an unknown key, a
  wrong type, and a value outside its range, each with the line number.
- `Config::keys` holds parsed shortcuts, one `Option<Shortcut>` for each
  `Action`. A `Shortcut` is a `Modifiers` bit set and a `Key`, which is a
  lowercase ASCII character or a `Named` key. `dartel-config` has no window
  dependency, so these types are its own, and the binary maps them to winit
  keys. The defaults differ only in the primary modifier, `PRIMARY`, which is
  `cmd` on macOS and `ctrl+shift` on Linux.
- The `[keys]` table is applied entry by entry, and then every entry of the
  table is checked against the shortcuts of all actions, so two actions can
  swap shortcuts in one file. A clash is reported at the later entry with the
  names of both actions.
- `Config::font_fallback` holds the names of `font.fallback` in file order, at
  most 16 names of 1 to 255 bytes each, so the count and each length fit in
  one byte of the state file.
- `Config::encode` writes a magic that includes a format number, the fixed
  width fields in little-endian order, two bytes for each action, the fallback
  fonts, and the font family. The two bytes are the modifier bits and the key,
  which is the ASCII byte of a character or `0x80` plus the index of a named
  key, and two zero bytes mean no shortcut. The fallback fonts are one byte for
  the count, then a length byte and the UTF-8 bytes of each name. The font
  family takes the rest of the file. `Config::decode` returns `None` for
  another magic, a short input, a value outside its range, a byte that names
  no key, two actions with one shortcut, more than 16 fallback fonts, an empty
  fallback name, or a name that is not UTF-8, and start-up then uses the
  defaults.
- `Locations::resolve` places the TOML file under `XDG_CONFIG_HOME` and the
  state file under `XDG_STATE_HOME`, with `~/.config` and `~/.local/state` as
  fallbacks on both platforms.
- `save` and `load` are the only writers. The `dartel config save` and
  `dartel config load` subcommands and the two prompts in the window call the
  same functions.
- A load in a window is applied to every window. Each one rebuilds its
  `Scene` for the font, the fallback fonts, and the padding, sets the palette
  and clipboard reading of every `Term` through `Term::set_palette` and
  `Term::set_clipboard_read`, and resizes every session. It
  replaces `View::config`, and the next key event reads the new shortcuts from
  it. `App` keeps the loaded `Config` too, so windows opened later use it.
  The scrollback limit applies to tabs opened after the load, and the window
  size in cells applies to windows opened after the load.
- `dartel config load` reaches every running Dartel through its reload
  socket. `App::new` starts a `Reload`, which owns the socket file
  `reload-PID.sock` in the directory of the state file and a `dartel-reload`
  thread that blocks in accept, whatever `Config::control` says. The
  directory is created when it is missing and set to mode 0700, and the
  socket file is created with mode 0600 after a leftover file at the same
  path is removed. A connection carries no data. The thread closes it
  without reading from it and sends `Signal::Reload`, and `App::follow`
  decodes the state file with `dartel_config::active` and runs `App::apply`
  only when the result differs from `App::config`. The subcommand connects to
  every `reload-*.sock` in that directory after `dartel_config::load` has kept
  the file, removes a file whose connection is refused because its process
  is gone, and ignores every other failure, so the load never fails on a
  socket. The prompt in a window and the settings window keep the state file
  without connecting. `App::finish`, and `App::exit` on macOS, drop the
  `Reload` before the event loop exits, which connects to the socket once so
  that the blocked accept returns and removes the file, as `Control` does.
  When the socket cannot be opened, such as for a path longer than a Unix
  socket path can be, `App::new` prints the reason and Dartel runs without
  it.
