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
    state -- "the writer connects to every other reload-PID.sock, App follow decodes" --> live
    config -- "save, Config to_toml" --> file
    config --> window["Settings window"]
    window -- "keep" --> state
    window --> live
    parse -- "Parsed warnings" --> report["config load, window notices, settings window"]
    config -- "Config warnings" --> report
```

- `Config::settings` parses the output of `Config::to_toml` and flattens it
  into one `Setting` per key in file order, with the value as the user types
  it: text without quotes, numbers as written, and the fallback fonts joined
  by commas. `Config::with` writes a TOML document of one table and one key
  from a typed value, in the form the key had in that output, and applies it
  to a copy of the `Config` through the same section functions that
  `Config::from_toml` uses. The settings window checks shortcuts and color
  codes with it. It returns a `Parsed` like `Config::from_toml`, and on
  failure the error of its one key, because one entry gives at most one
  error. An unknown key gets the closest whole key, such as `font.size`.
- `dartel_config::keep` writes the state file to a temporary file in the same
  directory, syncs it, and renames it over the old one, so a crash never
  leaves part of a file. Both `load` and the settings window go through it.
  The settings window never writes the TOML file.
- `Config::language` is `[interface] language`, `"en"` or `"ja"`, and a
  record of one byte in the state file. `words::words` gives the strings of
  the settings window, the prompts, the notices, and the warnings for it,
  and error messages stay in English.
- `Config::control` is `[control] enabled`, a boolean, and a record of one
  byte in the state file, `0` or `1`. `Config::settings` shows it as
  `true` or `false`, and `Config::with` accepts only those two words for it.
- `Config::control_scope` is `[control] scope`, one of `"read"`, `"opened"`,
  and `"all"`, which are `Scope::Read`, `Scope::Opened`, and `Scope::Every`,
  and a record of one byte in the state file with id 35, the index of the
  value in `Scope::ALL`. Its default and its upgrade value are both
  `Scope::Every`, which allows what earlier versions allowed.
  [Control socket](control-socket.md) describes the check.
- `Config::clipboard_read` is `[clipboard] read`, a boolean, and a record of
  one byte in the state file, `0` or `1`. `Session::spawn` and
  `View::apply` pass it to `Term::set_clipboard_read`, so an OSC 52 query is
  recorded only while it is on.
- `Config::paste` is the `[paste]` section, a `Paste` that holds `confirm`,
  `[paste] confirm`, a boolean, and a record of one byte in the state file,
  `0` or `1`, with id 20 after the record of the ligatures. It is a struct of its
  own because clippy pedantic refuses a fourth `bool` field in `Config`. A
  fresh install takes `true`, and a file without the record, a layout of
  0.2.0 to 0.7.2 included, or with a byte other than `0` and `1`, takes
  `false`, the paste of earlier versions. `View::pasted` reads it from
  `View::config`, as [Input](input.md) describes, so a load or a change
  applies to the next paste of every window.
- `Config::option_as_meta` is `[keyboard] option-as-meta`, one of `"left"`,
  `"right"`, `"both"`, and `"none"`, which are `Meta::Left`, `Meta::Right`,
  `Meta::Both`, and `Meta::Neither`, and a record of one byte in the state
  file, the index of the value in `Meta::ALL`. Its default and its upgrade
  value are both `Meta::Left`, the Option key that earlier versions made
  Meta. Every platform parses, keeps, and writes it, and only macOS reads it,
  as [Input](input.md) describes.
- `Config::cursor_shape` is `[cursor] shape`, `"block"`, `"bar"`, or
  `"underline"`, and a record of one byte, the index in `CursorShape::ALL`.
  `Config::cursor_blink` is `[cursor] blink`, a boolean, and a record of one
  byte, `0` or `1`. Both are a steady block for a fresh install and as the
  upgrade value, the cursor of earlier versions. `Session::spawn` and
  `View::apply` pass them to `Term::set_default_cursor` through
  `session::style_cursor`, which maps the `CursorShape` of `dartel-config` to
  the one of `dartel-term`, because `dartel-config` does not depend on
  `dartel-term`.
- `Config::cell_height` and `Config::cell_width` are `[font] cell-height`
  and `[font] cell-width`, integers in `CELL`, -8 to 32, and records of one
  byte with ids 25 and 26, the `i8` in two's complement. `from_toml` and
  `Config::decode` both check the range, and a record outside it or of
  another length keeps the upgrade value. `Config::ligatures` is
  `[font] ligatures`, a boolean in TOML that maps to `Ligatures::On` and
  `Ligatures::Off`, and a record of one byte with id 27, the index in
  `Ligatures::ALL`. It is an enum because clippy pedantic allows a struct at
  most three `bool` fields, and `Config` has them. The three records follow
  the records of the shell. Their defaults and upgrade values are the same, no
  adjustment and ligatures on, the cell and the ligatures of earlier
  versions. `edit::literal` writes a number with a leading minus sign as a
  TOML number, so `Config::with` reads a negative adjustment.
- `Config::font_features` is `[font] features`, an array of at most 32
  strings, each a tag of four ASCII letters or digits for a feature that is
  on, `-` and a tag for one that is off, or a tag, `=`, and a value.
  `FontFeature` keeps the tag and a `u16` value, 1 for on and 0 for off, and
  its `Display` writes the shortest of the three forms. The record has id 34
  after the records of the remote mode, six bytes for each feature, the tag
  and the value. `from_toml` rejects a tag that comes twice, and
  `Config::decode` keeps its first place and keeps the upgrade value for a
  record that has another length, more than 32 features, or another byte in a
  tag. The default and the upgrade value are an empty list, the features of
  earlier versions. `scene` in `app/view.rs` passes the list to `Scene::new`.
- `Config::ambiguous` is `[font] ambiguous-wide`, a boolean in TOML that maps
  to `Ambiguous::Wide` and `Ambiguous::Narrow`, and a record of one byte with
  id 28 after the record of the paste confirmation, the index in
  `Ambiguous::ALL`. It is an enum for the same reason as `Config::ligatures`.
  A fresh install and a file without the record, or with a byte other than
  `0` and `1`, take `Ambiguous::Narrow`, the width of earlier versions.
  `Session::spawn` and `View::apply` pass it to `Term::set_ambiguous` through
  `session::ambiguous`, which maps it to the `Ambiguous` of `dartel-term`, so
  a load or a change applies to the characters that every open tab writes
  after it, as [Terminal state](terminal-state.md) describes.
- `View::apply` builds a new `Scene` when `font.ligatures` or
  `font.features` changes, as for `font.family` and `font.fallback`, because
  `Fonts::new` decides `Fonts::ligatures` and the lookups of each face depend
  on the features. A change of an adjustment goes through `Scene::rescale`,
  and then the window asks for the size that `Scene::window_size` gives for
  the columns and lines that the window held before, unless it is full screen or
  maximized.
- `Config::hold` is `[shell] hold`, one of `"never"`, `"non-zero"`, and
  `"always"`, and a record of one byte in the state file, the index of the
  `Hold`, with id 16 after the records of the actions. A file without the
  record, or with a byte past the three, takes `Hold::Never`, the behavior
  before the setting, while a fresh install takes `Hold::NonZero`.
  `Session::spawn` and `View::apply` store it in the session, and the reader
  thread reads it once when the shell exits.
- `Config::program`, `Config::arguments`, and `Config::directory` are
  `[shell] program`, `arguments`, and `directory`, records 17, 18, and 19
  after the record of the hold. The program and the directory are their
  UTF-8 bytes, and the arguments are one byte for the count and then a length
  byte and the UTF-8 bytes of each argument, the form of the fallback fonts,
  with at most 32 arguments of 0 to 255 bytes. `from_toml` and `decode`
  reject anything else. Their defaults and their upgrade values are all
  empty, which start `$SHELL` as a login shell in the home directory as
  earlier versions did. `Config::settings` shows the arguments joined by
  commas, and the settings window applies them through
  `Config::with_items`, which writes the array from the list of fields
  as it is, so an argument may hold a comma or be empty.
  `Config::start_directory` expands a leading `~` of the directory with the
  home directory and gives `None` for an empty one, and
  `Config::missing_directory` is true when the path it gives is not a
  directory.
- `Session::spawn` builds the command in `launch`. The directory of the
  pane with the focus, of the pane that is split, or of `dartel open --cwd` and
  `dartel split --cwd` wins while it is a directory, then
  `Config::start_directory`, and `dartel_pty` falls back to `HOME` when that
  is not a directory either. When no directory of a tab won and
  `Config::missing_directory` holds, `launch` reports it and
  `Session::spawn` returns it with the session. `View::open` then shows
  `Words::missing_directory` around the setting as written through
  `View::notify`, after the new tab is selected, so every tab that falls back
  shows the notice and a tab that could not be opened shows none.
  The check is one `stat` of the configured path on the UI thread for each
  tab that opens, outside the lock of the `Term`. An empty program gives
  `Starter::login_shell` of `dartel-pty`, and any other program gives
  `Starter::program`, which sets the same environment without the dash
  of a login name. The arguments follow in both cases. `Session::spawn` starts
  it with `Pty::begin`, as [The start of a shell](shell-start.md) explains,
  and does not wait for the program. For a program that cannot start, the
  helper prints `dartel: cannot start PROGRAM: REASON` in the PTY and exits
  with 127 for a program that does not exist and 126 otherwise, so the tab
  ends through the reader thread as a tab whose shell failed, which
  `Hold::NonZero` keeps open with the message, and the UI thread never sees
  the error. When the helper itself cannot start, `Pty::begin` starts a
  `/bin/sh` in the same PTY that prints the reason and exits the same way.
- `Config::selection_background` is `[colors.selection] background`, a color
  and a record of three bytes with id 23. `Config::selection_foreground` is
  `[colors.selection] foreground`, an `Option<Rgb>` whose `None` keeps the
  color of the text. TOML writes `None` as `""`, the form `[keys]` uses for
  no shortcut, and its record with id 24 holds three bytes or none. A record
  of another length keeps the upgrade value. Both default to the selection
  that earlier versions drew, `dartel_color::SELECTION` behind the color of
  the text, so the default and the upgrade value are the same. `View::new` and
  `View::apply` pass both to `Scene::set_selection`.
- `Config::mouse` holds the keys of `[mouse]` in the struct `Mouse`.
  `Mouse::hide_while_typing` is `[mouse] hide-while-typing`, a boolean, and
  record 30, one byte, `0` or `1`. It is `true` for a fresh install and
  `false` as the upgrade value, because earlier versions never hid the
  pointer. `View` reads it as [Input](input.md) describes. `Config` keeps it
  in `Mouse` because clippy pedantic allows a struct at most three `bool`
  fields, and `Config` already has three.
- `Config::remote` holds the keys of `[remote]` in the struct `Remote`, the
  settings of `dartel serve` and `dartel connect`. `Remote::port` is
  `[remote] port`, a `u16` bounded by `PORT`, 1 to 65535, and record 31, two
  bytes. `Remote::bind` is `[remote] bind`, an `IpAddr`, which TOML writes as
  the text of the address and `from_toml` reads with the `FromStr` of
  `IpAddr`, so it takes an IPv4 or IPv6 address and refuses a host name, a
  port, brackets, spaces, and an empty string. Its record 32 holds the four
  octets of an IPv4 address or the sixteen of an IPv6 address, and a record
  of another length keeps the upgrade value. A fresh install and a file
  without the records take port 7422 and `0.0.0.0`. 7422 lies in the range
  7422 to 7425 that the IANA Service Name and Transport Protocol Port Number
  Registry lists as unassigned, and a fixed default lets a guest reach a host
  on a Tailscale network by its machine name alone. `Remote::hosts` is
  `[remote] hosts`, a list of `Host`, a name and an address each, which TOML
  writes as an array of inline tables and `from_toml` also reads as an array
  of tables. A load refuses more than `HOSTS`, 64, hosts, a name or address
  outside 1 to 255 bytes, an address that `split_host` refuses, and a name
  that appears twice. `split_host` is the parser of the address of
  `dartel connect`, which `dartel-control` calls too. Record 33 holds one
  byte for the count and then a length byte and the UTF-8 bytes of each name
  and each address, and a record that breaks one of the rules of a load keeps
  the upgrade value, except that a repeated name drops the later host. A
  fresh install and a file without the record have no hosts.
  `Config::with_hosts` writes a whole list through the path of the settings
  window.
- `Config::changes` is the record of the settings window, a `Change` for
  each key that the window changed since the last load or save, with the
  `Setting::value` it had before its first change, in the order of the first
  changes. It has no TOML key. `App::adopt` runs `Config::tracked` against
  `App::config` before it keeps a change of the window, so the record comes
  from the config in use and not from `Settings::draft`. `tracked` compares
  `Config::settings` of the two, adds a key whose value changed and that is
  not on the record, removes a key whose new value equals its value on the
  record, and keeps the rest. The font size shortcuts set only
  `Common::font_size`, so they never reach `Config` or the record.
- `Config::dropped` gives a `Dropped` for each key on the record whose value
  in a loaded `Config` differs from the value in use, in the order of
  `Config::settings`, with both values written as TOML literals by
  `edit::literal`. It compares values, so a file that sets the value in use,
  or leaves the key at a default equal to it, drops nothing.
- `dartel_config::read` parses a TOML file into `Parsed` without keeping it,
  and `dartel_config::load` is `read` and then `keep`. The load prompt calls
  `read` and `Config::dropped` against `View::config`. With no key, it keeps
  and applies the `Parsed` at once through `View::apply_load`. Otherwise it
  holds the `Parsed` and the keys in `Ask::Load` and shows the question of
  `Words::load_drops`. Enter passes the held `Parsed` to `View::apply_load`
  without reading the file again, and Escape drops it, so neither the
  settings nor the state file change. `dartel config load` decodes the
  state file with `active` before it loads, never asks, and prints a
  warning for each `Dropped` after the other warnings, with the exit status
  of a load.
- A load clears the record, because the `Config` of a file has none. A save,
  from the subcommand or from the prompt, writes the TOML file and then,
  when the record is not empty, keeps the config in use with an empty
  record and notifies the reload sockets, so every running Dartel drops it
  too. When that keep fails, the TOML file stays written, the record stays,
  and neither notifies the reload sockets, because the state file did not
  change. The subcommand prints `dartel: warning: settings were not kept`
  with the error before `settings saved to` and exits with success, and the
  prompt adds `settings were not kept` to its notices.
- The state file holds one record with id 64 for each change, after the
  record of the paste confirmation. Its value is one byte for the length of the key,
  the key, and then the value before the change, all UTF-8. Id 64 leaves the ids below it to
  settings. `Config::decode` skips a record whose length byte runs past it,
  whose key is empty or not UTF-8, or whose value is not UTF-8, and keeps
  the first record of a key. A file without such a record, including every
  file that 0.7.2 or an earlier version kept, decodes with an empty record,
  and a version that reads records but not id 64 skips them as it skips any
  unknown id.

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
- `Config::from_toml` starts from the defaults and reads every entry of the
  file. An unknown key, a wrong type, a value outside its range, an empty
  font family, a font named twice in the fallback fonts, a feature named
  twice, and a shortcut that would take a key from typing each add a `toml::Error` with the line number
  to a `Report`, and the reading goes on with the next entry. The section
  functions take the `Report` and record through `Report::set` and
  `Report::fail` instead of returning early. The errors come back sorted by
  line, so a key read through a dotted key or a later table is reported in
  file order. A syntax error of `dartel_toml::parse` comes alone, because the
  parser stops there. Without errors, `Config::from_toml` returns `Parsed`,
  the `Config` and the warnings found in the text, which are the colors
  written with an alpha channel other than `FF`, each with its line. An
  alpha of `FF` or `ff` gives no warning, because the color is opaque with
  it or without it.
- `closest` suggests a known name for an unknown key, action, shade, modifier,
  key name, or language code. It compares the lowercased name with each
  candidate through `edits`, which counts the insertions, deletions,
  substitutions, and, when asked, the swaps of two adjacent characters that
  turn one name into the other, editing no part twice, and
  takes the nearest one whose distance is at most a third of its length,
  rounded up, so a swapped pair of letters or one wrong letter finds it and a
  different word does not. The candidates of a key are the next part of the
  keys that `Config::settings` lists under the same section.
- `Config::warnings` checks what the text does not show and gives warnings
  without a line. `Rgb::contrast` of `dartel-color` measures the contrast
  ratio of WCAG from the relative luminance of the two colors, and it is
  taken of `colors.foreground` and
  `colors.cursor` on `colors.background` against 4.5:1 and 3:1, the
  thresholds of success criteria 1.4.3 and 1.4.11 of WCAG 2.2 at
  https://www.w3.org/TR/WCAG22/, and the ratio in the message is rounded
  down to two decimals, so a ratio below the threshold never reads as equal
  to it. The ANSI colors are not checked. Every font name is compared with
  the installed family names the caller passes, and a missing one gets the
  installed family with the highest score of at least 0.6, the first of
  equal scores, where the score is 1 minus the `edits` without swaps of the
  two lowercased names divided by the length of the longer name.
  `Library::names` lists every family name of every face in every language,
  because `Database::query` of `dartel-font` finds a family by any of its
  names, with the same case. Every feature of `font.features` is looked up
  among the tags the caller passes, which `Library::features` gives for the
  font family, or for the font that Dartel uses in its place when it is not
  installed. `warnings` in `app/mod.rs` reads both lists from a `Library` for
  `dartel config load` and the load prompt.
- A `Warning` is a line, for a warning found in the text, and an `Issue`,
  which holds what its text names: the key of a color with an alpha channel,
  the key of a contrast with the ratio rounded down to two decimals and its
  minimum, the key and the name of a font that is not installed with the
  closest installed family, or the key and the tag of a feature that the font
  lacks. The `Display` of `Warning` writes the English
  line that `dartel config load` prints, with `line N: ` before a warning
  that has a line. `dartel-config` holds no other language and does not
  depend on the `dartel` crate, so `Words::warning` and `Words::issue` in the
  binary build the text of a window from the parts of `Words` in the
  language of `Config::language`. The English parts give the bytes of
  `Display`.
- Warnings travel one way. A consumer shows `Parsed::warnings` and then
  `Config::warnings` of the loaded `Config`. `dartel config load` starts the
  font scan before it parses, joins it after a successful parse, and prints
  each warning in English to standard error. A load in a window gives each
  error or warning its own notice through `View::notify_each`, shown one
  after another for four seconds each, with the warnings in the language of
  the window when the load started and the errors in English. A notice
  wider than the window wraps onto as many lines as it needs, as
  [Rendering](rendering.md) describes. The settings window keeps
  `Config::warnings` of the applied `Config` in `Settings::warnings`,
  recomputed when it changes, and the warnings of the last `Config::with` in
  `Settings::typed`, and draws both under the error message at its bottom in
  the language of the window. A running Dartel that applies
  a load through its reload socket shows no notice, because the command that
  loaded printed the warnings, and its settings window recomputes
  `Settings::warnings` in `Settings::adopt`. Warnings never stop a load.
- `Config::keys` holds parsed shortcuts, one `Option<Shortcut>` for each
  `Action`. A `Shortcut` is a `Modifiers` bit set and a `Key`, which is a
  lowercase ASCII character or a `Named` key. `dartel-config` has no window
  dependency, so these types are its own, and the binary maps them to winit
  keys. The defaults differ only in the primary modifier, `PRIMARY`, which is
  `cmd` on macOS and `ctrl+shift` on Linux. The default that `border` or
  `exchange` builds, for a border or a swap of panes, adds `cmd` to it, because
  `ctrl+shift` with an arrow key, alone and with `alt`, is taken on Linux. The
  `FromStr` of `Shortcut` reads
  a name such as `ctrl+c` for the `[keys]` table and for `dartel send --keys`,
  and `Display` writes it. Only the table refuses a key that types text, such
  as `a` or `shift+enter`, because `Shortcut::typing` is checked in
  `from_toml`.
- The `[keys]` table is applied entry by entry, and then every entry of the
  table is checked against the shortcuts of all actions, so two actions can
  swap shortcuts in one file. A clash is reported at the later entry with the
  names of both actions.
- `Config::font_fallback` holds the names of `font.fallback` in file order, at
  most 16 names of 1 to 255 bytes each, so the count and each length fit in
  one byte of the state file.
- `Config::encode` writes `DARTEL` and the byte 1, a record for each field of
  `Config` in the order of their ids, a record for each action, the records
  16 to 19 of the shell settings, the records 25 to 27 of the cell and the
  ligatures, the record 20 of the paste confirmation, the record 28 of the
  width of ambiguous characters, the records 31 to 33 of the remote port,
  address, and hosts, the record 34 of the font features, the record 35 of
  the scope of the control socket, and then a record 64 for each change of the
  settings window. A record is a `u16` id and a `u32` length, both
  little-endian, and the value. Numbers
  are little-endian, a color is three bytes, the fallback fonts are one byte
  for the count and then a length byte and the UTF-8 bytes of each name, and
  the font family is its UTF-8 bytes. The record of an action holds the
  modifier bits and the key, which is the ASCII byte of a character or `0x80`
  plus the index of a named key, with two zero bytes for no shortcut, and then
  the name of the action.

```mermaid
flowchart LR
    header["DARTEL 01"] --> language["id 1, length 1, language"]
    language --> more["ids 2 to 14, 21 to 24, 29, and 30, one for each other field"]
    more --> paste["id 15, length 7, modifiers, key, paste"]
    paste --> actions["id 15 for each other action"]
    actions --> hold["id 16, length 1, hold"]
    hold --> shell["ids 17 to 19, the program, the arguments, and the directory"]
    shell --> cell["ids 25 to 27, the cell height, the cell width, and the ligatures"]
    cell --> confirm["id 20, length 1, paste confirm"]
    confirm --> ambiguous["id 28, length 1, ambiguous width"]
    ambiguous --> port["id 31, length 2, remote port"]
    port --> bind["id 32, length 4 or 16, remote address"]
    bind --> hosts["id 33, the saved remote hosts"]
    hosts --> features["id 34, the font features"]
    features --> scope["id 35, length 1, scope of the control socket"]
    scope --> change["id 64 for each change of the settings window"]
```

- `Config::decode` starts from `Config::upgraded`, the values that a kept
  file without a record gets, which differ from `Config::default` only for a
  setting that turns on a behavior that earlier versions did not have. It
  skips a record with an unknown id and the shortcut of an unknown action. It
  keeps the upgrade value for a record of another length, a value outside its
  range, a byte that names no key, more than 16 fallback fonts, an empty
  fallback name, or a name that is not UTF-8. A file cut inside a record keeps
  the records before the cut. Every shortcut record is read before an action
  without one gets its upgrade shortcut, and an action whose shortcut another
  action already holds gets none. An empty font family, which `from_toml`
  rejects, also keeps the upgrade value, a fallback font named twice keeps
  its first place, and a shortcut without a modifier, which `from_toml`
  rejects for a typing key, decodes as it was kept, so no file that an
  earlier version kept is refused for these rules.
- 0.2.0 and 0.2.1, 0.3.0 to 0.5.0, and 0.6.0 to 0.7.2 wrote a fixed layout
  that starts with `DARTEL`, the byte 0, and the byte `0x04`, `0x0b`, or
  `0x0d`. It holds the fixed width fields, two bytes for each action of that
  version, the language, control, and clipboard bytes that the version had,
  the fallback fonts, and the font family. `Config::decode` reads the three
  layouts, finds the actions of the shortcuts by the names those versions
  gave them, and returns `None` for such a file with a value outside its
  range, as those versions did. `active` rewrites a file of those layouts as
  records at once. An empty font family in such a layout decodes as the
  upgrade family, and the fallback fonts and shortcuts follow the records. For
  any other start, `Config::decode` returns `None`, and start-up uses
  `Config::default` and leaves the file as it is.
- `Locations::resolve` places the TOML file under `XDG_CONFIG_HOME` and the
  state file under `XDG_STATE_HOME`, with `~/.config` and `~/.local/state` as
  fallbacks on both platforms.
- `cell.txt` next to the state file is no setting. It holds the size of a cell
  in pixels of the last start with the `font.size`, `font.cell-width`,
  `font.cell-height`, and `font.family` it belongs to, and `Early::start` reads
  it to start the first shell before a font is loaded, as
  [Threads and data flow](threads-and-data-flow.md) describes. A file that is
  missing or belongs to other settings only makes that shell start later, and
  the next first window writes it again.
- `save` is the only writer of the TOML file. The `dartel config save`
  subcommand and the save prompt call it, `dartel config load` calls `load`,
  and the load prompt calls `read` and `keep`, the two halves of `load`, so
  that it can ask between them.
- A load in a window is applied to every window. Each one rebuilds its
  `Scene` for the font, the fallback fonts, the features, and the padding, sets the
  selection colors of the `Scene` through `Scene::set_selection`, sets the
  palette, clipboard reading, and the cursor of every `Term` through
  `Term::set_palette`, `Term::set_clipboard_read`, and
  `Term::set_default_cursor`, on macOS sets the Option keys that are Meta
  when they changed, shows a hidden pointer when hiding it while typing was
  turned off, and resizes the active session, and each other session when
  it is shown. It
  replaces `View::config`, and the next key event reads the new shortcuts from
  it. `App` keeps the loaded `Config` too, so windows opened later use it.
  The scrollback limit and the shell settings apply to tabs opened after the
  load, and the window size in cells applies to windows opened after the load.
- A load, from `dartel config load` or from the prompt in a window, and a
  change in the settings window reach every running Dartel through its
  reload socket. `App::new` starts a `Reload`, which owns the socket file
  `reload-PID.sock` in the directory of the state file and a `dartel-reload`
  thread that blocks in accept, whatever `Config::control` says. The
  directory is created when it is missing and set to mode 0700, and the
  socket file is created with mode 0600 after a leftover file at the same
  path is removed. A connection carries no data. The thread closes it
  without reading from it and sends `Signal::Reload`, and `App::follow`
  decodes the state file with `dartel_config::active` and runs `App::apply`
  only when the result differs from `App::config`. `reload::notify` connects
  to every `reload-*.sock` in that directory except the one of its own
  process, removes a file whose connection is refused because its process
  is gone, and ignores every other failure, so a load or a change never fails
  on a socket. The subcommand calls it after `dartel_config::load` has kept
  the file. `View::transfer`, after a load from the prompt has kept the file,
  and `App::adopt`, after `dartel_config::keep` has kept a change of the
  settings window, call `reload::announce`, which runs `notify` on a
  short-lived `dartel-notify` thread. A blocking connect on Linux waits while
  the backlog of a live socket is full, such as the socket of a stopped
  process, and the UI thread never waits on it. `App::follow` never connects,
  and it keeps the state file only when `active` rewrites a layout of an
  earlier version, which no writer that connects leaves, so a change that
  reaches a Dartel through its socket goes no further and two Dartels never
  pass it back and forth.
  `App::finish`, and `App::exit` on macOS, drop the
  `Reload` before the event loop exits, which connects to the socket once so
  that the blocked accept returns and removes the file, as `Control` does.
  When the socket cannot be opened, such as for a path longer than a Unix
  socket path can be, `App::new` prints the reason and Dartel runs without
  it.
