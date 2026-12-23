use dartel_config::{Action, Issue, Language, Warning, quoted};

pub struct Words {
    pub actions: [&'static str; Action::ALL.len()],
    pub find: &'static str,
    pub save_to: &'static str,
    pub load_from: &'static str,
    pub tab_title: &'static str,
    pub mouse_on: &'static str,
    pub mouse_off: &'static str,
    pub unknown_command: &'static str,
    pub busy: &'static str,
    pub close_running: &'static str,
    pub close_pane_running: &'static str,
    pub close_window_running: &'static str,
    pub paste_lines: [&'static str; 3],
    #[cfg(target_os = "macos")]
    pub quit_running: &'static str,
    pub no_output: &'static str,
    pub host_listens: [&'static str; 2],
    pub host_already: [&'static str; 2],
    pub host_stopped: &'static str,
    pub no_host: &'static str,
    pub missing_directory: [&'static str; 2],
    pub narrow_pane: &'static str,
    pub full_tab: &'static str,
    pub open_link: &'static str,
    pub copy_link: &'static str,
    pub connect_host: &'static str,
    pub save_host: &'static str,
    pub host_name: &'static str,
    pub host_saved: [&'static str; 2],
    pub exit_code: [&'static str; 2],
    pub exit_signal: [&'static str; 2],
    pub panicked: &'static str,
    pub panicked_log: [&'static str; 2],
    pub close_key: [&'static str; 2],
    pub exited_tab: &'static str,
    pub saved: [&'static str; 2],
    pub loaded: [&'static str; 2],
    pub at_line: [&'static str; 2],
    pub alpha_ignored: [&'static str; 2],
    pub low_contrast: [&'static str; 4],
    pub not_installed: [&'static str; 3],
    pub not_installed_closest: [&'static str; 4],
    pub lacking: [&'static str; 3],
    pub load_drops: [&'static str; 3],
    pub title: &'static str,
    pub general: &'static str,
    pub language: &'static str,
    pub control: &'static str,
    pub enabled: &'static str,
    pub control_scope: &'static str,
    pub control_scopes: [&'static str; 3],
    pub control_note: &'static str,
    pub clipboard_read: &'static str,
    pub clipboard_read_note: &'static str,
    pub confirm_paste: &'static str,
    pub confirm_paste_note: &'static str,
    #[cfg(target_os = "macos")]
    pub option_as_meta: &'static str,
    #[cfg(target_os = "macos")]
    pub option_keys: [&'static str; 4],
    #[cfg(target_os = "macos")]
    pub option_as_meta_note: &'static str,
    pub skill: &'static str,
    pub export: &'static str,
    pub skill_note: &'static str,
    pub font: &'static str,
    pub window: &'static str,
    pub family: &'static str,
    pub fallback: &'static str,
    pub add: &'static str,
    pub remove: &'static str,
    pub size: &'static str,
    pub cell_height: &'static str,
    pub cell_width: &'static str,
    pub cell_note: &'static str,
    pub ligatures: &'static str,
    pub features: &'static str,
    pub add_feature: &'static str,
    pub ambiguous: &'static str,
    pub ambiguous_note: &'static str,
    pub columns: &'static str,
    pub lines: &'static str,
    pub padding: &'static str,
    pub scrollback: &'static str,
    pub new_windows: &'static str,
    pub new_tabs: &'static str,
    pub shape: &'static str,
    pub shapes: [&'static str; 3],
    pub blink: &'static str,
    pub cursor_note: &'static str,
    pub shell: &'static str,
    pub program: &'static str,
    pub program_note: &'static str,
    pub arguments: &'static str,
    pub add_argument: &'static str,
    pub directory: &'static str,
    pub directory_note: &'static str,
    pub hold: &'static str,
    pub holds: [&'static str; 3],
    pub hold_note: &'static str,
    pub mouse: &'static str,
    pub hide_while_typing: &'static str,
    pub mouse_note: &'static str,
    pub remote: &'static str,
    pub port: &'static str,
    pub bind: &'static str,
    pub remote_note: &'static str,
    pub hosts: &'static str,
    pub name: &'static str,
    pub address: &'static str,
    pub add_host: &'static str,
    pub hosts_note: &'static str,
    pub colors: &'static str,
    pub foreground: &'static str,
    pub background: &'static str,
    pub cursor: &'static str,
    pub normal: &'static str,
    pub bright: &'static str,
    pub shades: [&'static str; 8],
    pub selection: &'static str,
    pub selected_text: &'static str,
    pub keep_text: &'static str,
    pub shortcuts: &'static str,
    pub shortcut_hint: &'static str,
}

const ENGLISH: Words = Words {
    actions: [
        "Paste",
        "Copy",
        "Copy Output",
        "Find\u{2026}",
        "Previous Prompt",
        "Next Prompt",
        "New Tab",
        "Close Pane or Tab",
        "New Window",
        "Previous Tab",
        "Next Tab",
        "Select Tab 1",
        "Select Tab 2",
        "Select Tab 3",
        "Select Tab 4",
        "Select Tab 5",
        "Select Tab 6",
        "Select Tab 7",
        "Select Tab 8",
        "Select Tab 9",
        "Bigger",
        "Smaller",
        "Default Size",
        "Save Settings\u{2026}",
        "Load Settings\u{2026}",
        "Page Up",
        "Page Down",
        "Allow Mouse Reporting",
        "Settings\u{2026}",
        "Command Palette\u{2026}",
        "Filter Output\u{2026}",
        "Run Command Again",
        "Copy Mode",
        "Toggle Full Screen",
        "Secure Keyboard Entry",
        "Start Remote Host",
        "Stop Remote Host",
        "Split Right",
        "Split Below",
        "Select Pane on the Left",
        "Select Pane on the Right",
        "Select Pane Above",
        "Select Pane Below",
        "Enlarge or Restore Pane",
        "Make Panes Equal",
        "Move Border Left",
        "Move Border Right",
        "Move Border Up",
        "Move Border Down",
        "Swap with Pane on the Left",
        "Swap with Pane on the Right",
        "Swap with Pane Above",
        "Swap with Pane Below",
        "Move Pane to New Tab",
        "Move Pane to Previous Tab",
        "Move Pane to Next Tab",
    ],
    find: "find: ",
    save_to: "save settings to: ",
    load_from: "load settings from: ",
    tab_title: "tab title: ",
    mouse_on: "mouse reporting on",
    mouse_off: "mouse reporting off",
    unknown_command: "the command line of this command was not recorded",
    busy: "a command is running",
    close_running: "a command is running, Enter closes the tab and kills it, Escape cancels",
    close_pane_running: "a command is running, Enter closes the pane and kills it, Escape cancels",
    close_window_running: "a command is running in this window, Enter closes the window and kills it, Escape cancels",
    paste_lines: [
        "the pasted text has ",
        " line, Enter pastes it, Escape cancels",
        " lines, Enter pastes them, Escape cancels",
    ],
    #[cfg(target_os = "macos")]
    quit_running: "a command is running, Enter quits Dartel and kills it, Escape cancels",
    no_output: "this command printed nothing",
    host_listens: ["the host listens on ", ""],
    host_already: ["a host already listens on ", ""],
    host_stopped: "the host stopped",
    no_host: "no host runs",
    missing_directory: [
        "`shell.directory` ",
        " does not exist, the shell started in the home directory",
    ],
    narrow_pane: "the pane is too small to split",
    full_tab: "the other tab has no room for this pane",
    open_link: "Open Link",
    copy_link: "Copy Link",
    connect_host: "Connect to ",
    save_host: "Save This Host\u{2026}",
    host_name: "host name: ",
    host_saved: ["the host was saved as ", ""],
    exit_code: ["the process exited with status ", ""],
    exit_signal: ["the process was ended by signal ", ""],
    panicked: "the thread that reads the output panicked",
    panicked_log: [
        "the thread that reads the output panicked, the report is in ",
        "",
    ],
    close_key: [
        ", press a key to close the tab",
        ", press a key to close the pane",
    ],
    exited_tab: "[exited] ",
    saved: ["settings saved to ", ""],
    loaded: ["settings loaded from ", ""],
    at_line: ["line ", ": "],
    alpha_ignored: ["`", "` has an alpha channel, which is ignored"],
    low_contrast: [
        "`",
        "` on `colors.background` has a contrast ratio of ",
        ":1, below ",
        ":1",
    ],
    not_installed: ["`", "` ", " is not installed"],
    not_installed_closest: [
        "`",
        "` ",
        " is not installed, the closest installed family is ",
        "",
    ],
    lacking: ["`", "` ", " is not a feature of the font"],
    load_drops: [
        "the load replaces changes made in the settings window to ",
        ", ",
        ", Enter loads, Escape cancels",
    ],
    title: "Settings",
    general: "General",
    language: "Language",
    control: "Control socket",
    enabled: "Enabled",
    control_scope: "Socket access",
    control_scopes: [
        "Read all tabs, change none",
        "Only tabs opened through the socket",
        "All tabs",
    ],
    control_note: "While it is enabled, programs that run as your user can list, read, and type into tabs within this access. A line along the top of a tab marks that text was typed into it through the socket.",
    clipboard_read: "Clipboard reading",
    clipboard_read_note: "While it is enabled, programs that run in a tab can read the clipboard through OSC 52.",
    confirm_paste: "Paste confirmation",
    confirm_paste_note: "A paste with a newline or another control character other than the tab character asks first in a tab without bracketed paste.",
    #[cfg(target_os = "macos")]
    option_as_meta: "Option as Meta",
    #[cfg(target_os = "macos")]
    option_keys: ["Left", "Right", "Both", "None"],
    #[cfg(target_os = "macos")]
    option_as_meta_note: "An Option key that is not Meta types the characters of the keyboard layout.",
    skill: "Claude Code skill",
    export: "Export",
    skill_note: "Writes ~/.claude/skills/dartel/SKILL.md. Pressing it again replaces the file.",
    font: "Font",
    window: "Window",
    family: "Font family",
    fallback: "Fallback fonts",
    add: "Add a fallback font",
    remove: "Remove",
    size: "Size",
    cell_height: "Cell height",
    cell_width: "Cell width",
    cell_note: "Pixels added to the height and the width of the cell that the font gives.",
    ligatures: "Ligatures",
    features: "OpenType features",
    add_feature: "Add a feature",
    ambiguous: "Wide ambiguous characters",
    ambiguous_note: "\u{25cb}, \u{2605}, \u{203b}, and similar characters take two cells in later output.",
    columns: "Columns",
    lines: "Lines",
    padding: "Padding",
    scrollback: "Scrollback lines",
    new_windows: "Applies to windows opened later.",
    new_tabs: "Applies to tabs opened later.",
    shape: "Shape",
    shapes: ["Block", "Bar", "Underline"],
    blink: "Blinking",
    cursor_note: "A program in a tab can change both. The cursor blinks only while the window has the focus.",
    shell: "Shell",
    program: "Program",
    program_note: "Empty starts $SHELL as a login shell.",
    arguments: "Arguments",
    add_argument: "Add an argument",
    directory: "Start directory",
    directory_note: "Empty is the home directory, and ~ stands for it.",
    hold: "When the shell exits",
    holds: [
        "Close the tab",
        "Keep the tab open after a failure",
        "Keep the tab open",
    ],
    hold_note: "A failure is an exit status other than 0 or a signal. A key closes a tab that stays open.",
    mouse: "Mouse",
    hide_while_typing: "Hide while typing",
    mouse_note: "Moving the mouse or pressing a button shows the pointer again.",
    remote: "Remote",
    port: "Port",
    bind: "Listen address",
    hosts: "Hosts",
    name: "Name",
    address: "Address",
    add_host: "Add a host",
    hosts_note: "The command palette lists these hosts and opens a remote tab to the one chosen. An address without a port uses the port above.",
    remote_note: "dartel serve listens on this address and port. dartel connect uses the port for a host given without one.",
    colors: "Colors",
    foreground: "Foreground",
    background: "Background",
    cursor: "Cursor",
    normal: "Normal",
    bright: "Bright",
    shades: [
        "Black", "Red", "Green", "Yellow", "Blue", "Magenta", "Cyan", "White",
    ],
    selection: "Selection",
    selected_text: "Selected text",
    keep_text: "Keep the color of the text",
    shortcuts: "Shortcuts",
    shortcut_hint: "Type a shortcut such as cmd+shift+c and press Enter. An empty field leaves the action without a shortcut.",
};

const JAPANESE: Words = Words {
    actions: [
        "\u{30da}\u{30fc}\u{30b9}\u{30c8}",
        "\u{30b3}\u{30d4}\u{30fc}",
        "\u{51fa}\u{529b}\u{3092}\u{30b3}\u{30d4}\u{30fc}",
        "\u{691c}\u{7d22}\u{2026}",
        "\u{524d}\u{306e}\u{30d7}\u{30ed}\u{30f3}\u{30d7}\u{30c8}",
        "\u{6b21}\u{306e}\u{30d7}\u{30ed}\u{30f3}\u{30d7}\u{30c8}",
        "\u{65b0}\u{898f}\u{30bf}\u{30d6}",
        "\u{30da}\u{30a4}\u{30f3}\u{307e}\u{305f}\u{306f}\u{30bf}\u{30d6}\u{3092}\u{9589}\u{3058}\u{308b}",
        "\u{65b0}\u{898f}\u{30a6}\u{30a4}\u{30f3}\u{30c9}\u{30a6}",
        "\u{524d}\u{306e}\u{30bf}\u{30d6}",
        "\u{6b21}\u{306e}\u{30bf}\u{30d6}",
        "\u{30bf}\u{30d6} 1 \u{3092}\u{9078}\u{629e}",
        "\u{30bf}\u{30d6} 2 \u{3092}\u{9078}\u{629e}",
        "\u{30bf}\u{30d6} 3 \u{3092}\u{9078}\u{629e}",
        "\u{30bf}\u{30d6} 4 \u{3092}\u{9078}\u{629e}",
        "\u{30bf}\u{30d6} 5 \u{3092}\u{9078}\u{629e}",
        "\u{30bf}\u{30d6} 6 \u{3092}\u{9078}\u{629e}",
        "\u{30bf}\u{30d6} 7 \u{3092}\u{9078}\u{629e}",
        "\u{30bf}\u{30d6} 8 \u{3092}\u{9078}\u{629e}",
        "\u{30bf}\u{30d6} 9 \u{3092}\u{9078}\u{629e}",
        "\u{62e1}\u{5927}",
        "\u{7e2e}\u{5c0f}",
        "\u{5143}\u{306e}\u{30b5}\u{30a4}\u{30ba}",
        "\u{8a2d}\u{5b9a}\u{3092}\u{4fdd}\u{5b58}\u{2026}",
        "\u{8a2d}\u{5b9a}\u{3092}\u{8aad}\u{307f}\u{8fbc}\u{3080}\u{2026}",
        "1 \u{30da}\u{30fc}\u{30b8}\u{4e0a}\u{3078}",
        "1 \u{30da}\u{30fc}\u{30b8}\u{4e0b}\u{3078}",
        "\u{30de}\u{30a6}\u{30b9}\u{30ec}\u{30dd}\u{30fc}\u{30c8}\u{3092}\u{8a31}\u{53ef}",
        "\u{8a2d}\u{5b9a}\u{2026}",
        "\u{30b3}\u{30de}\u{30f3}\u{30c9}\u{30d1}\u{30ec}\u{30c3}\u{30c8}\u{2026}",
        "\u{51fa}\u{529b}\u{3092}\u{7d5e}\u{308a}\u{8fbc}\u{3080}\u{2026}",
        "\u{30b3}\u{30de}\u{30f3}\u{30c9}\u{3092}\u{518d}\u{5b9f}\u{884c}",
        "\u{30b3}\u{30d4}\u{30fc}\u{30e2}\u{30fc}\u{30c9}",
        "\u{30d5}\u{30eb}\u{30b9}\u{30af}\u{30ea}\u{30fc}\u{30f3}\u{8868}\u{793a}\u{3092}\u{5207}\u{308a}\u{66ff}\u{3048}",
        "\u{30bb}\u{30ad}\u{30e5}\u{30a2}\u{306a}\u{30ad}\u{30fc}\u{30dc}\u{30fc}\u{30c9}\u{5165}\u{529b}",
        "\u{30ea}\u{30e2}\u{30fc}\u{30c8}\u{306e}\u{30db}\u{30b9}\u{30c8}\u{3092}\u{958b}\u{59cb}",
        "\u{30ea}\u{30e2}\u{30fc}\u{30c8}\u{306e}\u{30db}\u{30b9}\u{30c8}\u{3092}\u{505c}\u{6b62}",
        "\u{53f3}\u{306b}\u{5206}\u{5272}",
        "\u{4e0b}\u{306b}\u{5206}\u{5272}",
        "\u{5de6}\u{306e}\u{30da}\u{30a4}\u{30f3}\u{3078}\u{79fb}\u{52d5}",
        "\u{53f3}\u{306e}\u{30da}\u{30a4}\u{30f3}\u{3078}\u{79fb}\u{52d5}",
        "\u{4e0a}\u{306e}\u{30da}\u{30a4}\u{30f3}\u{3078}\u{79fb}\u{52d5}",
        "\u{4e0b}\u{306e}\u{30da}\u{30a4}\u{30f3}\u{3078}\u{79fb}\u{52d5}",
        "\u{30da}\u{30a4}\u{30f3}\u{3092}\u{62e1}\u{5927}\u{307e}\u{305f}\u{306f}\u{5143}\u{306b}\u{623b}\u{3059}",
        "\u{30da}\u{30a4}\u{30f3}\u{306e}\u{5927}\u{304d}\u{3055}\u{3092}\u{305d}\u{308d}\u{3048}\u{308b}",
        "\u{5883}\u{754c}\u{3092}\u{5de6}\u{3078}\u{79fb}\u{52d5}",
        "\u{5883}\u{754c}\u{3092}\u{53f3}\u{3078}\u{79fb}\u{52d5}",
        "\u{5883}\u{754c}\u{3092}\u{4e0a}\u{3078}\u{79fb}\u{52d5}",
        "\u{5883}\u{754c}\u{3092}\u{4e0b}\u{3078}\u{79fb}\u{52d5}",
        "\u{5de6}\u{306e}\u{30da}\u{30a4}\u{30f3}\u{3068}\u{5165}\u{308c}\u{66ff}\u{3048}",
        "\u{53f3}\u{306e}\u{30da}\u{30a4}\u{30f3}\u{3068}\u{5165}\u{308c}\u{66ff}\u{3048}",
        "\u{4e0a}\u{306e}\u{30da}\u{30a4}\u{30f3}\u{3068}\u{5165}\u{308c}\u{66ff}\u{3048}",
        "\u{4e0b}\u{306e}\u{30da}\u{30a4}\u{30f3}\u{3068}\u{5165}\u{308c}\u{66ff}\u{3048}",
        "\u{30da}\u{30a4}\u{30f3}\u{3092}\u{65b0}\u{3057}\u{3044}\u{30bf}\u{30d6}\u{3078}\u{79fb}\u{52d5}",
        "\u{30da}\u{30a4}\u{30f3}\u{3092}\u{524d}\u{306e}\u{30bf}\u{30d6}\u{3078}\u{79fb}\u{52d5}",
        "\u{30da}\u{30a4}\u{30f3}\u{3092}\u{6b21}\u{306e}\u{30bf}\u{30d6}\u{3078}\u{79fb}\u{52d5}",
    ],
    find: "\u{691c}\u{7d22}: ",
    save_to: "\u{8a2d}\u{5b9a}\u{306e}\u{4fdd}\u{5b58}\u{5148}: ",
    load_from: "\u{8a2d}\u{5b9a}\u{306e}\u{8aad}\u{307f}\u{8fbc}\u{307f}\u{5143}: ",
    tab_title: "\u{30bf}\u{30d6}\u{306e}\u{30bf}\u{30a4}\u{30c8}\u{30eb}: ",
    mouse_on: "\u{30de}\u{30a6}\u{30b9}\u{30ec}\u{30dd}\u{30fc}\u{30c8} \u{30aa}\u{30f3}",
    mouse_off: "\u{30de}\u{30a6}\u{30b9}\u{30ec}\u{30dd}\u{30fc}\u{30c8} \u{30aa}\u{30d5}",
    unknown_command: "\u{3053}\u{306e}\u{30b3}\u{30de}\u{30f3}\u{30c9}\u{306e}\u{5185}\u{5bb9}\u{306f}\u{8a18}\u{9332}\u{3055}\u{308c}\u{3066}\u{3044}\u{307e}\u{305b}\u{3093}",
    busy: "\u{30b3}\u{30de}\u{30f3}\u{30c9}\u{306e}\u{5b9f}\u{884c}\u{4e2d}\u{3067}\u{3059}",
    close_running: "\u{30b3}\u{30de}\u{30f3}\u{30c9}\u{306e}\u{5b9f}\u{884c}\u{4e2d}\u{3067}\u{3059}\u{3002}Enter \u{3067}\u{30bf}\u{30d6}\u{3092}\u{9589}\u{3058}\u{3066}\u{30b3}\u{30de}\u{30f3}\u{30c9}\u{3092}\u{7d42}\u{4e86}\u{3001}Esc \u{3067}\u{53d6}\u{308a}\u{6d88}\u{3057}",
    close_pane_running: "\u{30b3}\u{30de}\u{30f3}\u{30c9}\u{306e}\u{5b9f}\u{884c}\u{4e2d}\u{3067}\u{3059}\u{3002}Enter \u{3067}\u{30da}\u{30a4}\u{30f3}\u{3092}\u{9589}\u{3058}\u{3066}\u{30b3}\u{30de}\u{30f3}\u{30c9}\u{3092}\u{7d42}\u{4e86}\u{3001}Esc \u{3067}\u{53d6}\u{308a}\u{6d88}\u{3057}",
    close_window_running: "\u{3053}\u{306e}\u{30a6}\u{30a4}\u{30f3}\u{30c9}\u{30a6}\u{3067}\u{30b3}\u{30de}\u{30f3}\u{30c9}\u{306e}\u{5b9f}\u{884c}\u{4e2d}\u{3067}\u{3059}\u{3002}Enter \u{3067}\u{30a6}\u{30a4}\u{30f3}\u{30c9}\u{30a6}\u{3092}\u{9589}\u{3058}\u{3066}\u{30b3}\u{30de}\u{30f3}\u{30c9}\u{3092}\u{7d42}\u{4e86}\u{3001}Esc \u{3067}\u{53d6}\u{308a}\u{6d88}\u{3057}",
    paste_lines: [
        "\u{8cbc}\u{308a}\u{4ed8}\u{3051}\u{308b}\u{30c6}\u{30ad}\u{30b9}\u{30c8}\u{306f} ",
        " \u{884c}\u{3067}\u{3059}\u{3002}Enter \u{3067}\u{8cbc}\u{308a}\u{4ed8}\u{3051}\u{3001}Esc \u{3067}\u{53d6}\u{308a}\u{6d88}\u{3057}",
        " \u{884c}\u{3067}\u{3059}\u{3002}Enter \u{3067}\u{8cbc}\u{308a}\u{4ed8}\u{3051}\u{3001}Esc \u{3067}\u{53d6}\u{308a}\u{6d88}\u{3057}",
    ],
    #[cfg(target_os = "macos")]
    quit_running: "\u{30b3}\u{30de}\u{30f3}\u{30c9}\u{306e}\u{5b9f}\u{884c}\u{4e2d}\u{3067}\u{3059}\u{3002}Enter \u{3067} Dartel \u{3068}\u{30b3}\u{30de}\u{30f3}\u{30c9}\u{3092}\u{7d42}\u{4e86}\u{3001}Esc \u{3067}\u{53d6}\u{308a}\u{6d88}\u{3057}",
    no_output: "\u{3053}\u{306e}\u{30b3}\u{30de}\u{30f3}\u{30c9}\u{306e}\u{51fa}\u{529b}\u{306f}\u{3042}\u{308a}\u{307e}\u{305b}\u{3093}",
    host_listens: [
        "\u{30db}\u{30b9}\u{30c8}\u{306f} ",
        " \u{3067}\u{5f85}\u{3061}\u{53d7}\u{3051}\u{3066}\u{3044}\u{307e}\u{3059}",
    ],
    host_already: [
        "\u{30db}\u{30b9}\u{30c8}\u{306f}\u{3059}\u{3067}\u{306b} ",
        " \u{3067}\u{5f85}\u{3061}\u{53d7}\u{3051}\u{3066}\u{3044}\u{307e}\u{3059}",
    ],
    host_stopped: "\u{30db}\u{30b9}\u{30c8}\u{3092}\u{505c}\u{6b62}\u{3057}\u{307e}\u{3057}\u{305f}",
    no_host: "\u{30db}\u{30b9}\u{30c8}\u{306f}\u{52d5}\u{3044}\u{3066}\u{3044}\u{307e}\u{305b}\u{3093}",
    missing_directory: [
        "`shell.directory` \u{306e} ",
        " \u{306f}\u{5b58}\u{5728}\u{3057}\u{307e}\u{305b}\u{3093}\u{3002}\u{30db}\u{30fc}\u{30e0}\u{30c7}\u{30a3}\u{30ec}\u{30af}\u{30c8}\u{30ea}\u{3067}\u{30b7}\u{30a7}\u{30eb}\u{3092}\u{8d77}\u{52d5}\u{3057}\u{307e}\u{3057}\u{305f}",
    ],
    narrow_pane: "\u{30da}\u{30a4}\u{30f3}\u{304c}\u{5c0f}\u{3055}\u{3059}\u{304e}\u{3066}\u{5206}\u{5272}\u{3067}\u{304d}\u{307e}\u{305b}\u{3093}",
    full_tab: "\u{79fb}\u{52d5}\u{5148}\u{306e}\u{30bf}\u{30d6}\u{304c}\u{72ed}\u{3059}\u{304e}\u{3066}\u{30da}\u{30a4}\u{30f3}\u{3092}\u{8ffd}\u{52a0}\u{3067}\u{304d}\u{307e}\u{305b}\u{3093}",
    open_link: "\u{30ea}\u{30f3}\u{30af}\u{3092}\u{958b}\u{304f}",
    copy_link: "\u{30ea}\u{30f3}\u{30af}\u{3092}\u{30b3}\u{30d4}\u{30fc}",
    connect_host: "\u{63a5}\u{7d9a}: ",
    save_host: "\u{3053}\u{306e}\u{30db}\u{30b9}\u{30c8}\u{3092}\u{4fdd}\u{5b58}\u{2026}",
    host_name: "\u{30db}\u{30b9}\u{30c8}\u{306e}\u{540d}\u{524d}: ",
    host_saved: [
        "\u{30db}\u{30b9}\u{30c8}\u{3092} ",
        " \u{3068}\u{3057}\u{3066}\u{4fdd}\u{5b58}\u{3057}\u{307e}\u{3057}\u{305f}",
    ],
    exit_code: [
        "\u{30d7}\u{30ed}\u{30bb}\u{30b9}\u{306f}\u{7d42}\u{4e86}\u{30b3}\u{30fc}\u{30c9} ",
        " \u{3067}\u{7d42}\u{4e86}\u{3057}\u{307e}\u{3057}\u{305f}",
    ],
    exit_signal: [
        "\u{30d7}\u{30ed}\u{30bb}\u{30b9}\u{306f}\u{30b7}\u{30b0}\u{30ca}\u{30eb} ",
        " \u{3067}\u{7d42}\u{4e86}\u{3057}\u{307e}\u{3057}\u{305f}",
    ],
    panicked: "\u{51fa}\u{529b}\u{3092}\u{8aad}\u{3080}\u{30b9}\u{30ec}\u{30c3}\u{30c9}\u{304c} panic \u{3057}\u{307e}\u{3057}\u{305f}",
    panicked_log: [
        "\u{51fa}\u{529b}\u{3092}\u{8aad}\u{3080}\u{30b9}\u{30ec}\u{30c3}\u{30c9}\u{304c} panic \u{3057}\u{307e}\u{3057}\u{305f}\u{3002}\u{30ec}\u{30dd}\u{30fc}\u{30c8}\u{306f} ",
        " \u{306b}\u{3042}\u{308a}\u{307e}\u{3059}",
    ],
    close_key: [
        "\u{3002}\u{30ad}\u{30fc}\u{3092}\u{62bc}\u{3059}\u{3068}\u{30bf}\u{30d6}\u{3092}\u{9589}\u{3058}\u{307e}\u{3059}",
        "\u{3002}\u{30ad}\u{30fc}\u{3092}\u{62bc}\u{3059}\u{3068}\u{30da}\u{30a4}\u{30f3}\u{3092}\u{9589}\u{3058}\u{307e}\u{3059}",
    ],
    exited_tab: "[\u{7d42}\u{4e86}] ",
    saved: [
        "\u{8a2d}\u{5b9a}\u{3092} ",
        " \u{306b}\u{4fdd}\u{5b58}\u{3057}\u{307e}\u{3057}\u{305f}",
    ],
    loaded: [
        "\u{8a2d}\u{5b9a}\u{3092} ",
        " \u{304b}\u{3089}\u{8aad}\u{307f}\u{8fbc}\u{307f}\u{307e}\u{3057}\u{305f}",
    ],
    at_line: ["", " \u{884c}\u{76ee}: "],
    alpha_ignored: [
        "`",
        "` \u{306e}\u{30a2}\u{30eb}\u{30d5}\u{30a1}\u{30c1}\u{30e3}\u{30f3}\u{30cd}\u{30eb}\u{306f}\u{7121}\u{8996}\u{3055}\u{308c}\u{307e}\u{3059}",
    ],
    low_contrast: [
        "`",
        "` \u{3068} `colors.background` \u{306e}\u{30b3}\u{30f3}\u{30c8}\u{30e9}\u{30b9}\u{30c8}\u{6bd4}\u{306f} ",
        ":1 \u{3067}\u{3001}",
        ":1 \u{3092}\u{4e0b}\u{56de}\u{3063}\u{3066}\u{3044}\u{307e}\u{3059}",
    ],
    not_installed: [
        "`",
        "` \u{306e} ",
        " \u{306f}\u{30a4}\u{30f3}\u{30b9}\u{30c8}\u{30fc}\u{30eb}\u{3055}\u{308c}\u{3066}\u{3044}\u{307e}\u{305b}\u{3093}",
    ],
    not_installed_closest: [
        "`",
        "` \u{306e} ",
        " \u{306f}\u{30a4}\u{30f3}\u{30b9}\u{30c8}\u{30fc}\u{30eb}\u{3055}\u{308c}\u{3066}\u{3044}\u{307e}\u{305b}\u{3093}\u{3002}\u{30a4}\u{30f3}\u{30b9}\u{30c8}\u{30fc}\u{30eb}\u{6e08}\u{307f}\u{3067}\u{3082}\u{3063}\u{3068}\u{3082}\u{8fd1}\u{3044}\u{30d5}\u{30a9}\u{30f3}\u{30c8}\u{306f} ",
        " \u{3067}\u{3059}",
    ],
    lacking: [
        "`",
        "` \u{306e} ",
        " \u{306f}\u{30d5}\u{30a9}\u{30f3}\u{30c8}\u{306b}\u{306a}\u{3044}\u{6a5f}\u{80fd}\u{3067}\u{3059}",
    ],
    load_drops: [
        "\u{8a2d}\u{5b9a}\u{30a6}\u{30a4}\u{30f3}\u{30c9}\u{30a6}\u{3067}\u{5909}\u{66f4}\u{3057}\u{305f} ",
        "\u{3001}",
        " \u{306f}\u{8aad}\u{307f}\u{8fbc}\u{3080}\u{3068}\u{5931}\u{308f}\u{308c}\u{307e}\u{3059}\u{3002}Enter \u{3067}\u{8aad}\u{307f}\u{8fbc}\u{307f}\u{3001}Esc \u{3067}\u{53d6}\u{308a}\u{6d88}\u{3057}",
    ],
    title: "\u{8a2d}\u{5b9a}",
    general: "\u{4e00}\u{822c}",
    language: "\u{8a00}\u{8a9e}",
    control: "\u{5236}\u{5fa1}\u{30bd}\u{30b1}\u{30c3}\u{30c8}",
    enabled: "\u{6709}\u{52b9}",
    control_scope: "\u{64cd}\u{4f5c}\u{3067}\u{304d}\u{308b}\u{7bc4}\u{56f2}",
    control_scopes: [
        "\u{8aad}\u{307f}\u{53d6}\u{308a}\u{3060}\u{3051}",
        "\u{30bd}\u{30b1}\u{30c3}\u{30c8}\u{3067}\u{958b}\u{3044}\u{305f}\u{30bf}\u{30d6}\u{3060}\u{3051}",
        "\u{3059}\u{3079}\u{3066}\u{306e}\u{30bf}\u{30d6}",
    ],
    control_note: "\u{6709}\u{52b9}\u{306a}\u{9593}\u{306f}\u{3001}\u{540c}\u{3058}\u{30e6}\u{30fc}\u{30b6}\u{30fc}\u{3067}\u{52d5}\u{304f}\u{30d7}\u{30ed}\u{30b0}\u{30e9}\u{30e0}\u{304c}\u{3001}\u{3053}\u{306e}\u{7bc4}\u{56f2}\u{3067}\u{30bf}\u{30d6}\u{3092}\u{4e00}\u{89a7}\u{3057}\u{3001}\u{5185}\u{5bb9}\u{3092}\u{8aad}\u{307f}\u{3001}\u{5165}\u{529b}\u{3067}\u{304d}\u{307e}\u{3059}\u{3002}\u{30bd}\u{30b1}\u{30c3}\u{30c8}\u{7d4c}\u{7531}\u{3067}\u{5165}\u{529b}\u{3055}\u{308c}\u{305f}\u{30bf}\u{30d6}\u{306b}\u{306f}\u{3001}\u{4e0a}\u{7aef}\u{306b}\u{7dda}\u{304c}\u{4ed8}\u{304d}\u{307e}\u{3059}\u{3002}",
    clipboard_read: "\u{30af}\u{30ea}\u{30c3}\u{30d7}\u{30dc}\u{30fc}\u{30c9}\u{306e}\u{8aad}\u{307f}\u{53d6}\u{308a}",
    clipboard_read_note: "\u{6709}\u{52b9}\u{306a}\u{9593}\u{306f}\u{3001}\u{30bf}\u{30d6}\u{3067}\u{52d5}\u{304f}\u{30d7}\u{30ed}\u{30b0}\u{30e9}\u{30e0}\u{304c} OSC 52 \u{3067}\u{30af}\u{30ea}\u{30c3}\u{30d7}\u{30dc}\u{30fc}\u{30c9}\u{306e}\u{5185}\u{5bb9}\u{3092}\u{8aad}\u{307f}\u{53d6}\u{308c}\u{307e}\u{3059}\u{3002}",
    confirm_paste: "\u{8cbc}\u{308a}\u{4ed8}\u{3051}\u{306e}\u{78ba}\u{8a8d}",
    confirm_paste_note: "bracketed paste \u{3092}\u{4f7f}\u{308f}\u{306a}\u{3044}\u{30bf}\u{30d6}\u{3067}\u{306f}\u{3001}\u{6539}\u{884c}\u{306a}\u{3069}\u{3001}\u{30bf}\u{30d6}\u{6587}\u{5b57}\u{4ee5}\u{5916}\u{306e}\u{5236}\u{5fa1}\u{6587}\u{5b57}\u{3092}\u{8cbc}\u{308a}\u{4ed8}\u{3051}\u{308b}\u{524d}\u{306b}\u{78ba}\u{8a8d}\u{3057}\u{307e}\u{3059}\u{3002}",
    #[cfg(target_os = "macos")]
    option_as_meta: "Meta \u{306b}\u{3059}\u{308b} Option \u{30ad}\u{30fc}",
    #[cfg(target_os = "macos")]
    option_keys: [
        "\u{5de6}",
        "\u{53f3}",
        "\u{4e21}\u{65b9}",
        "\u{306a}\u{3057}",
    ],
    #[cfg(target_os = "macos")]
    option_as_meta_note: "Meta \u{3067}\u{306a}\u{3044} Option \u{30ad}\u{30fc}\u{306f}\u{3001}\u{30ad}\u{30fc}\u{30dc}\u{30fc}\u{30c9}\u{914d}\u{5217}\u{306e}\u{6587}\u{5b57}\u{3092}\u{5165}\u{529b}\u{3057}\u{307e}\u{3059}\u{3002}",
    skill: "Claude Code \u{306e}\u{30b9}\u{30ad}\u{30eb}",
    export: "\u{66f8}\u{304d}\u{51fa}\u{3059}",
    skill_note: "~/.claude/skills/dartel/SKILL.md \u{306b}\u{66f8}\u{304d}\u{51fa}\u{3057}\u{3001}\u{3082}\u{3046}\u{4e00}\u{5ea6}\u{62bc}\u{3059}\u{3068}\u{7f6e}\u{304d}\u{63db}\u{3048}\u{307e}\u{3059}\u{3002}",
    font: "\u{30d5}\u{30a9}\u{30f3}\u{30c8}",
    window: "\u{30a6}\u{30a4}\u{30f3}\u{30c9}\u{30a6}",
    family: "\u{30d5}\u{30a9}\u{30f3}\u{30c8}",
    fallback: "\u{4e88}\u{5099}\u{306e}\u{30d5}\u{30a9}\u{30f3}\u{30c8}",
    add: "\u{4e88}\u{5099}\u{306e}\u{30d5}\u{30a9}\u{30f3}\u{30c8}\u{3092}\u{8ffd}\u{52a0}",
    remove: "\u{524a}\u{9664}",
    size: "\u{30b5}\u{30a4}\u{30ba}",
    cell_height: "\u{30bb}\u{30eb}\u{306e}\u{9ad8}\u{3055}",
    cell_width: "\u{30bb}\u{30eb}\u{306e}\u{5e45}",
    cell_note: "\u{30d5}\u{30a9}\u{30f3}\u{30c8}\u{304b}\u{3089}\u{6c7a}\u{307e}\u{308b}\u{30bb}\u{30eb}\u{306e}\u{9ad8}\u{3055}\u{3068}\u{5e45}\u{306b}\u{52a0}\u{3048}\u{308b}\u{30d4}\u{30af}\u{30bb}\u{30eb}\u{6570}\u{3067}\u{3059}\u{3002}",
    ligatures: "\u{5408}\u{5b57}",
    features: "OpenType \u{6a5f}\u{80fd}",
    add_feature: "\u{6a5f}\u{80fd}\u{3092}\u{8ffd}\u{52a0}",
    ambiguous: "\u{66d6}\u{6627}\u{306a}\u{5e45}\u{306e}\u{6587}\u{5b57}\u{3092}\u{5168}\u{89d2}\u{306b}",
    ambiguous_note: "\u{25cb}\u{3001}\u{2605}\u{3001}\u{203b} \u{306a}\u{3069}\u{3092}\u{3053}\u{308c}\u{4ee5}\u{964d}\u{306e}\u{51fa}\u{529b}\u{304b}\u{3089} 2 \u{30bb}\u{30eb}\u{3067}\u{8868}\u{793a}\u{3057}\u{307e}\u{3059}\u{3002}",
    columns: "\u{5217}\u{6570}",
    lines: "\u{884c}\u{6570}",
    padding: "\u{4f59}\u{767d}",
    scrollback: "\u{30b9}\u{30af}\u{30ed}\u{30fc}\u{30eb}\u{30d0}\u{30c3}\u{30af}\u{306e}\u{884c}\u{6570}",
    new_windows: "\u{3053}\u{306e}\u{3042}\u{3068}\u{958b}\u{304f}\u{30a6}\u{30a4}\u{30f3}\u{30c9}\u{30a6}\u{304b}\u{3089}\u{53cd}\u{6620}\u{3055}\u{308c}\u{307e}\u{3059}\u{3002}",
    new_tabs: "\u{3053}\u{306e}\u{3042}\u{3068}\u{958b}\u{304f}\u{30bf}\u{30d6}\u{304b}\u{3089}\u{53cd}\u{6620}\u{3055}\u{308c}\u{307e}\u{3059}\u{3002}",
    shape: "\u{5f62}",
    shapes: [
        "\u{30d6}\u{30ed}\u{30c3}\u{30af}",
        "\u{7e26}\u{7dda}",
        "\u{4e0b}\u{7dda}",
    ],
    blink: "\u{70b9}\u{6ec5}",
    cursor_note: "\u{30bf}\u{30d6}\u{3067}\u{52d5}\u{304f}\u{30d7}\u{30ed}\u{30b0}\u{30e9}\u{30e0}\u{306f}\u{3069}\u{3061}\u{3089}\u{3082}\u{5909}\u{3048}\u{3089}\u{308c}\u{307e}\u{3059}\u{3002}\u{30ab}\u{30fc}\u{30bd}\u{30eb}\u{306f}\u{30a6}\u{30a4}\u{30f3}\u{30c9}\u{30a6}\u{306b}\u{30d5}\u{30a9}\u{30fc}\u{30ab}\u{30b9}\u{304c}\u{3042}\u{308b}\u{9593}\u{3060}\u{3051}\u{70b9}\u{6ec5}\u{3057}\u{307e}\u{3059}\u{3002}",
    shell: "\u{30b7}\u{30a7}\u{30eb}",
    program: "\u{30d7}\u{30ed}\u{30b0}\u{30e9}\u{30e0}",
    program_note: "\u{7a7a}\u{6b04}\u{306a}\u{3089} $SHELL \u{3092}\u{30ed}\u{30b0}\u{30a4}\u{30f3}\u{30b7}\u{30a7}\u{30eb}\u{3068}\u{3057}\u{3066}\u{8d77}\u{52d5}\u{3057}\u{307e}\u{3059}\u{3002}",
    arguments: "\u{5f15}\u{6570}",
    add_argument: "\u{5f15}\u{6570}\u{3092}\u{8ffd}\u{52a0}",
    directory: "\u{958b}\u{59cb}\u{30c7}\u{30a3}\u{30ec}\u{30af}\u{30c8}\u{30ea}",
    directory_note: "\u{7a7a}\u{6b04}\u{306a}\u{3089}\u{30db}\u{30fc}\u{30e0}\u{30c7}\u{30a3}\u{30ec}\u{30af}\u{30c8}\u{30ea}\u{3067}\u{3059}\u{3002}~ \u{3082}\u{4f7f}\u{3048}\u{307e}\u{3059}\u{3002}",
    hold: "\u{30b7}\u{30a7}\u{30eb}\u{306e}\u{7d42}\u{4e86}\u{6642}",
    holds: [
        "\u{30bf}\u{30d6}\u{3092}\u{9589}\u{3058}\u{308b}",
        "\u{5931}\u{6557}\u{3057}\u{305f}\u{3068}\u{304d}\u{306f}\u{30bf}\u{30d6}\u{3092}\u{6b8b}\u{3059}",
        "\u{30bf}\u{30d6}\u{3092}\u{6b8b}\u{3059}",
    ],
    hold_note: "\u{5931}\u{6557}\u{306f} 0 \u{4ee5}\u{5916}\u{306e}\u{7d42}\u{4e86}\u{30b3}\u{30fc}\u{30c9}\u{304b}\u{30b7}\u{30b0}\u{30ca}\u{30eb}\u{3067}\u{306e}\u{7d42}\u{4e86}\u{3067}\u{3059}\u{3002}\u{6b8b}\u{3063}\u{305f}\u{30bf}\u{30d6}\u{306f}\u{30ad}\u{30fc}\u{3067}\u{9589}\u{3058}\u{307e}\u{3059}\u{3002}",
    mouse: "\u{30de}\u{30a6}\u{30b9}",
    hide_while_typing: "\u{5165}\u{529b}\u{4e2d}\u{306f}\u{96a0}\u{3059}",
    mouse_note: "\u{30de}\u{30a6}\u{30b9}\u{3092}\u{52d5}\u{304b}\u{3059}\u{304b}\u{30dc}\u{30bf}\u{30f3}\u{3092}\u{62bc}\u{3059}\u{3068}\u{30dd}\u{30a4}\u{30f3}\u{30bf}\u{30fc}\u{304c}\u{623b}\u{308a}\u{307e}\u{3059}\u{3002}",
    remote: "\u{30ea}\u{30e2}\u{30fc}\u{30c8}",
    port: "\u{30dd}\u{30fc}\u{30c8}",
    bind: "\u{5f85}\u{3061}\u{53d7}\u{3051}\u{308b}\u{30a2}\u{30c9}\u{30ec}\u{30b9}",
    hosts: "\u{30db}\u{30b9}\u{30c8}",
    name: "\u{540d}\u{524d}",
    address: "\u{30a2}\u{30c9}\u{30ec}\u{30b9}",
    add_host: "\u{30db}\u{30b9}\u{30c8}\u{3092}\u{8ffd}\u{52a0}",
    hosts_note: "\u{30b3}\u{30de}\u{30f3}\u{30c9}\u{30d1}\u{30ec}\u{30c3}\u{30c8}\u{306b}\u{3053}\u{308c}\u{3089}\u{306e}\u{30db}\u{30b9}\u{30c8}\u{304c}\u{4e26}\u{3073}\u{3001}\u{9078}\u{3093}\u{3060}\u{30db}\u{30b9}\u{30c8}\u{306b}\u{30ea}\u{30e2}\u{30fc}\u{30c8}\u{306e}\u{30bf}\u{30d6}\u{3092}\u{958b}\u{304d}\u{307e}\u{3059}\u{3002}\u{30dd}\u{30fc}\u{30c8}\u{306e}\u{306a}\u{3044}\u{30a2}\u{30c9}\u{30ec}\u{30b9}\u{306b}\u{306f}\u{4e0a}\u{306e}\u{30dd}\u{30fc}\u{30c8}\u{3092}\u{4f7f}\u{3044}\u{307e}\u{3059}\u{3002}",
    remote_note: "dartel serve \u{304c}\u{5f85}\u{3061}\u{53d7}\u{3051}\u{308b}\u{30a2}\u{30c9}\u{30ec}\u{30b9}\u{3068}\u{30dd}\u{30fc}\u{30c8}\u{3067}\u{3059}\u{3002}dartel connect \u{306f}\u{30dd}\u{30fc}\u{30c8}\u{3092}\u{4ed8}\u{3051}\u{305a}\u{306b}\u{6307}\u{5b9a}\u{3057}\u{305f}\u{30db}\u{30b9}\u{30c8}\u{306b}\u{3053}\u{306e}\u{30dd}\u{30fc}\u{30c8}\u{3067}\u{3064}\u{306a}\u{304e}\u{307e}\u{3059}\u{3002}",
    colors: "\u{8272}",
    foreground: "\u{6587}\u{5b57}",
    background: "\u{80cc}\u{666f}",
    cursor: "\u{30ab}\u{30fc}\u{30bd}\u{30eb}",
    normal: "\u{901a}\u{5e38}",
    bright: "\u{660e}\u{308b}\u{3044}\u{8272}",
    shades: [
        "\u{9ed2}",
        "\u{8d64}",
        "\u{7dd1}",
        "\u{9ec4}",
        "\u{9752}",
        "\u{30de}\u{30bc}\u{30f3}\u{30bf}",
        "\u{30b7}\u{30a2}\u{30f3}",
        "\u{767d}",
    ],
    selection: "\u{9078}\u{629e}\u{7bc4}\u{56f2}",
    selected_text: "\u{9078}\u{629e}\u{3057}\u{305f}\u{6587}\u{5b57}",
    keep_text: "\u{6587}\u{5b57}\u{306e}\u{8272}\u{306e}\u{307e}\u{307e}",
    shortcuts: "\u{30b7}\u{30e7}\u{30fc}\u{30c8}\u{30ab}\u{30c3}\u{30c8}",
    shortcut_hint: "cmd+shift+c \u{306e}\u{3088}\u{3046}\u{306b}\u{5165}\u{529b}\u{3057}\u{3066} Enter \u{3092}\u{62bc}\u{3057}\u{307e}\u{3059}\u{3002}\u{7a7a}\u{6b04}\u{306b}\u{3059}\u{308b}\u{3068}\u{30b7}\u{30e7}\u{30fc}\u{30c8}\u{30ab}\u{30c3}\u{30c8}\u{306a}\u{3057}\u{306b}\u{306a}\u{308a}\u{307e}\u{3059}\u{3002}",
};

#[must_use]
pub fn words(language: Language) -> &'static Words {
    match language {
        Language::English => &ENGLISH,
        Language::Japanese => &JAPANESE,
    }
}

#[must_use]
pub fn language_name(language: Language) -> &'static str {
    match language {
        Language::English => "English",
        Language::Japanese => "\u{65e5}\u{672c}\u{8a9e}",
    }
}

impl Words {
    #[must_use]
    pub fn issue(&self, issue: &Issue) -> String {
        match issue {
            Issue::Alpha { key } => {
                format!("{}{key}{}", self.alpha_ignored[0], self.alpha_ignored[1])
            }
            Issue::Contrast { key, ratio, least } => format!(
                "{}{key}{}{ratio:.2}{}{least}{}",
                self.low_contrast[0],
                self.low_contrast[1],
                self.low_contrast[2],
                self.low_contrast[3]
            ),
            Issue::Missing {
                key,
                name,
                closest: None,
            } => format!(
                "{}{key}{}{}{}",
                self.not_installed[0],
                self.not_installed[1],
                quoted(name),
                self.not_installed[2]
            ),
            Issue::Missing {
                key,
                name,
                closest: Some(closest),
            } => format!(
                "{}{key}{}{}{}{}{}",
                self.not_installed_closest[0],
                self.not_installed_closest[1],
                quoted(name),
                self.not_installed_closest[2],
                quoted(closest),
                self.not_installed_closest[3]
            ),
            Issue::Lacking { key, name } => format!(
                "{}{key}{}{}{}",
                self.lacking[0],
                self.lacking[1],
                quoted(name),
                self.lacking[2]
            ),
        }
    }

    #[must_use]
    pub fn warning(&self, warning: &Warning) -> String {
        match warning.line {
            Some(line) => format!(
                "{}{line}{}{}",
                self.at_line[0],
                self.at_line[1],
                self.issue(&warning.issue)
            ),
            None => self.issue(&warning.issue),
        }
    }
}

#[cfg(test)]
mod tests {
    use dartel_config::{Issue, Language, Warning};

    use super::words;

    fn issues() -> [Issue; 5] {
        [
            Issue::Alpha {
                key: "colors.normal.red".to_owned(),
            },
            Issue::Contrast {
                key: "colors.foreground",
                ratio: 4.47,
                least: 4.5,
            },
            Issue::Missing {
                key: "font.fallback",
                name: "Wingdings".to_owned(),
                closest: None,
            },
            Issue::Missing {
                key: "font.family",
                name: "DejaVu Sans Mnoo".to_owned(),
                closest: Some("DejaVu Sans Mono".to_owned()),
            },
            Issue::Lacking {
                key: "font.features",
                name: "ss99".to_owned(),
            },
        ]
    }

    #[test]
    fn english_issues_read_as_config_load_prints_them() {
        for issue in issues() {
            assert_eq!(words(Language::English).issue(&issue), issue.to_string());
        }
    }

    #[test]
    fn english_warnings_with_a_line_read_as_config_load_prints_them() {
        for issue in issues() {
            let warning = Warning {
                line: Some(12),
                issue,
            };
            assert_eq!(
                words(Language::English).warning(&warning),
                warning.to_string()
            );
        }
    }

    #[test]
    fn japanese_warning_starts_with_its_line() {
        assert_eq!(
            words(Language::Japanese).warning(&Warning {
                line: Some(3),
                issue: Issue::Alpha {
                    key: "colors.cursor".to_owned()
                },
            }),
            "3 \u{884c}\u{76ee}: `colors.cursor` \u{306e}\u{30a2}\u{30eb}\u{30d5}\u{30a1}\u{30c1}\u{30e3}\u{30f3}\u{30cd}\u{30eb}\u{306f}\u{7121}\u{8996}\u{3055}\u{308c}\u{307e}\u{3059}"
        );
    }

    #[test]
    fn japanese_contrast_gives_the_ratio_and_its_minimum() {
        assert_eq!(
            words(Language::Japanese).issue(&Issue::Contrast {
                key: "colors.cursor",
                ratio: 2.84,
                least: 3.0,
            }),
            "`colors.cursor` \u{3068} `colors.background` \u{306e}\u{30b3}\u{30f3}\u{30c8}\u{30e9}\u{30b9}\u{30c8}\u{6bd4}\u{306f} 2.84:1 \u{3067}\u{3001}3:1 \u{3092}\u{4e0b}\u{56de}\u{3063}\u{3066}\u{3044}\u{307e}\u{3059}"
        );
    }

    #[test]
    fn japanese_missing_font_gives_the_closest_installed_family() {
        assert_eq!(
            words(Language::Japanese).issue(&Issue::Missing {
                key: "font.family",
                name: "DejaVu Sans Mnoo".to_owned(),
                closest: Some("DejaVu Sans Mono".to_owned()),
            }),
            "`font.family` \u{306e} \"DejaVu Sans Mnoo\" \u{306f}\u{30a4}\u{30f3}\u{30b9}\u{30c8}\u{30fc}\u{30eb}\u{3055}\u{308c}\u{3066}\u{3044}\u{307e}\u{305b}\u{3093}\u{3002}\u{30a4}\u{30f3}\u{30b9}\u{30c8}\u{30fc}\u{30eb}\u{6e08}\u{307f}\u{3067}\u{3082}\u{3063}\u{3068}\u{3082}\u{8fd1}\u{3044}\u{30d5}\u{30a9}\u{30f3}\u{30c8}\u{306f} \"DejaVu Sans Mono\" \u{3067}\u{3059}"
        );
    }

    #[test]
    fn japanese_lacking_feature_names_the_feature() {
        assert_eq!(
            words(Language::Japanese).issue(&Issue::Lacking {
                key: "font.features",
                name: "ss99".to_owned(),
            }),
            "`font.features` \u{306e} \"ss99\" \u{306f}\u{30d5}\u{30a9}\u{30f3}\u{30c8}\u{306b}\u{306a}\u{3044}\u{6a5f}\u{80fd}\u{3067}\u{3059}"
        );
    }

    #[test]
    fn japanese_missing_font_without_a_close_family_names_only_the_font() {
        assert_eq!(
            words(Language::Japanese).issue(&Issue::Missing {
                key: "font.fallback",
                name: "Wingdings".to_owned(),
                closest: None,
            }),
            "`font.fallback` \u{306e} \"Wingdings\" \u{306f}\u{30a4}\u{30f3}\u{30b9}\u{30c8}\u{30fc}\u{30eb}\u{3055}\u{308c}\u{3066}\u{3044}\u{307e}\u{305b}\u{3093}"
        );
    }
}
