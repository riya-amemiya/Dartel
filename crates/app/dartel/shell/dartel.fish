set -g __dartel_mark A
if string match -qr '^(4\.([1-9]|\d\d)|[5-9]|\d\d)' -- $version
    set -g __dartel_mark 'A;click_events=1'
end
if not functions -q __dartel_shown_prompt; and not string match -qr '^(4\.([3-9]|\d\d)|[5-9]|\d\d)' -- $version
    set -g __dartel_unmarked
end

function __dartel_prompt --on-event fish_prompt
    set -l code $status
    if set -q __dartel_running
        set -e __dartel_running
        printf '\e]133;D;%s\a' $code
    end
    if test "$PWD" != "$__dartel_directory"
        set -g __dartel_directory $PWD
        printf '\e]7;file://%s%s\a' $hostname (string escape --style=url -- $PWD)
    end
    printf '\e]133;%s\a' $__dartel_mark
    if set -q __dartel_unmarked
        set -e __dartel_unmarked
        functions --copy fish_prompt __dartel_shown_prompt
        function fish_prompt
            __dartel_shown_prompt $argv
            printf '\e]133;B\a'
        end
    end
end

function __dartel_preexec --on-event fish_preexec
    set -g __dartel_running
    printf '\e]133;C;cmdline_url=%s\a' (string escape --style=url -- "$argv[1]")
end

function __dartel_command
    set -l words (commandline -opc)
    set -q words[2]; and contains -- $words[2] $argv
end

function __dartel_count
    set -l words (commandline -opc)
    test (count $words) -eq $argv[1]
end

function __dartel_mux
    set -l words (commandline -opc)
    set -q words[3]; and test "$words[2]" = mux; and contains -- $words[3] $argv
end

function __dartel_needs_id
    set -l words (commandline -opc)
    set -q words[2]; and contains -- $words[2] read history screenshot send split run wait focus close title; or return 1
    set -e words[1..2]
    while set -q words[1]
        switch $words[1]
            case --socket --cwd --lines --since --command --timeout --text --idle
                set -e words[1]
                set -q words[1]; and set -e words[1]
            case '--*'
                set -e words[1]
            case '*'
                return 1
        end
    end
end

function __dartel_tabs
    "$DARTEL_BIN" list 2>/dev/null | while read -l line
        set -l fields (string split \t -- $line)
        if test -n "$fields[7]"
            printf '%s\t%s\n' $fields[1] $fields[7]
        else
            printf '%s\t%s\n' $fields[1] $fields[6]
        end
    end
end

complete -c dartel -f
complete -c dartel -n '__dartel_count 1' -l help -d 'Print the help'
complete -c dartel -n '__dartel_count 1' -l version -d 'Print the version'
complete -c dartel -n '__dartel_count 1' -a config -d 'Save the settings to a TOML file, or load one'
complete -c dartel -n '__dartel_count 1' -a shell -d 'Print the shell integration script'
complete -c dartel -n '__dartel_count 1' -a icat -d 'Show image files'
complete -c dartel -n '__dartel_count 1' -a show-key -d 'Print the bytes that each key sends'
complete -c dartel -n '__dartel_count 1' -a record -d 'Save what a shell prints to a file'
complete -c dartel -n '__dartel_count 1' -a replay -d 'Play a recording'
complete -c dartel -n '__dartel_count 1' -a clipboard -d 'Copy to or paste from the clipboard'
complete -c dartel -n '__dartel_count 1' -a grep -d 'Search files for a pattern'
complete -c dartel -n '__dartel_count 1' -a mux -d 'Run shells in sessions with windows and panes'
complete -c dartel -n '__dartel_count 1' -a find -d 'List files whose names match a pattern'
complete -c dartel -n '__dartel_count 1' -a key -d 'Print the public key of this machine'
complete -c dartel -n '__dartel_count 1' -a serve -d 'Host shells of this machine for the remote mode'
complete -c dartel -n '__dartel_count 1' -a list -d 'Print the tabs of every window'
complete -c dartel -n '__dartel_count 1' -a stats -d 'Print what Dartel and the programs in its tabs cost, every second'
complete -c dartel -n '__dartel_count 1' -a read -d 'Print the text of a tab'
complete -c dartel -n '__dartel_count 1' -a history -d 'Print the commands that ran in a tab'
complete -c dartel -n '__dartel_count 1' -a screenshot -d 'Save a tab to a PNG file'
complete -c dartel -n '__dartel_count 1' -a send -d 'Type text into a tab'
complete -c dartel -n '__dartel_count 1' -a open -d 'Open a tab'
complete -c dartel -n '__dartel_count 1' -a split -d 'Split a tab into panes'
complete -c dartel -n '__dartel_count 1' -a run -d 'Run a command in a tab and print its output'
complete -c dartel -n '__dartel_count 1' -a wait -d 'Wait until the command in a tab ends or a condition holds'
complete -c dartel -n '__dartel_count 1' -a focus -d 'Bring a tab to the front'
complete -c dartel -n '__dartel_count 1' -a close -d 'Close a tab'
complete -c dartel -n '__dartel_count 1' -a title -d 'Set the title of a tab'
complete -c dartel -n '__dartel_count 1' -a connect -d 'Open a tab on a shell of another machine'
complete -c dartel -n '__dartel_command config shell icat show-key replay clipboard grep mux find key serve list stats read history screenshot send open split run wait focus close title connect' -l help -d 'Print the help'
complete -c dartel -n '__dartel_command record; and __dartel_count 2' -l help -d 'Print the help'
complete -c dartel -n '__dartel_command config; and __dartel_count 2' -a 'save load'
complete -c dartel -n '__dartel_command config; and __dartel_count 3' -F
complete -c dartel -n '__dartel_command shell; and __dartel_count 2' -a 'zsh bash fish'
complete -c dartel -n '__dartel_command clipboard; and __dartel_count 2' -a 'copy paste'
complete -c dartel -n '__dartel_command mux; and __dartel_count 2' -a new -d 'Start a session'
complete -c dartel -n '__dartel_command mux; and __dartel_count 2' -a attach -d 'Show a running session'
complete -c dartel -n '__dartel_command mux; and __dartel_count 2' -a list -d 'Print every session'
complete -c dartel -n '__dartel_command mux; and __dartel_count 2' -a kill -d 'End a session'
complete -c dartel -n '__dartel_command mux; and __dartel_count 2' -a open -d 'Start a session that no terminal shows'
complete -c dartel -n '__dartel_command mux; and __dartel_count 2' -a read -d 'Print the text of a session'
complete -c dartel -n '__dartel_command mux; and __dartel_count 2' -a send -d 'Type text into a session'
complete -c dartel -n '__dartel_command mux; and __dartel_count 2' -a wait -d 'Wait until the command in a session ends'
complete -c dartel -n '__dartel_mux open' -l name -x -d 'Name the session NAME'
complete -c dartel -n '__dartel_mux open' -l cwd -x -a '(__fish_complete_directories)' -d 'Start the shell in DIR'
complete -c dartel -n '__dartel_mux open' -xa '(__fish_complete_subcommand --fcs-skip=3 -- --name --cwd)'
complete -c dartel -n '__dartel_mux read' -l lines -x -d 'Print the last N rows'
complete -c dartel -n '__dartel_mux read' -l output -d 'Print the output of the last command'
complete -c dartel -n '__dartel_mux send' -l enter -d 'Add a carriage return after the text'
complete -c dartel -n '__dartel_mux wait' -l timeout -x -d 'Stop waiting after SECONDS'
complete -c dartel -n '__dartel_command serve; and __dartel_count 2' -a stop -d 'Stop the running host'
complete -c dartel -n '__dartel_command serve; and __dartel_count 2' -a allow -d 'Let in the public key of a guest'
complete -c dartel -n '__dartel_command serve; and __dartel_count 2' -a install -d 'Start the host at every login'
complete -c dartel -n '__dartel_command serve; and __dartel_count 2' -l foreground -d 'Run the host in this process'
complete -c dartel -n '__dartel_command icat' -F
complete -c dartel -n '__dartel_command show-key' -l kitty -d 'Show each key in the kitty keyboard protocol'
complete -c dartel -n '__dartel_command record; and __dartel_count 2' -F
complete -c dartel -n '__dartel_command record; and not __dartel_count 2' -xa '(__fish_complete_subcommand --fcs-skip=3)'
complete -c dartel -n '__dartel_command replay' -F
complete -c dartel -n '__dartel_command replay' -l speed -x -d 'Divide every pause by N'
complete -c dartel -n '__dartel_command replay' -l idle -x -d 'Cut every pause to at most SECONDS'
complete -c dartel -n '__dartel_command grep' -F
complete -c dartel -n '__dartel_command find' -F
complete -c dartel -n '__dartel_command grep' -s i -d 'Ignore case'
complete -c dartel -n '__dartel_command grep' -s F -d 'Take the pattern as a fixed string'
complete -c dartel -n '__dartel_command list stats read history screenshot send open split run wait focus close title connect' -l socket -r -F -d 'Talk to the control socket at PATH'
complete -c dartel -n '__dartel_command connect' -a '(__fish_print_hostnames)'
complete -c dartel -n __dartel_needs_id -a '(__dartel_tabs)'
complete -c dartel -n '__dartel_command read' -l lines -x -d 'Print the last N rows'
complete -c dartel -n '__dartel_command read' -l position -d 'Print the position of the tab before the text'
complete -c dartel -n '__dartel_command read' -l since -x -d 'Print only the lines written after POSITION'
complete -c dartel -n '__dartel_command read' -l output -d 'Print the output of the last command'
complete -c dartel -n '__dartel_command read' -l command -x -d 'Print the output of command N of history'
complete -c dartel -n '__dartel_command read' -l json -d 'Print the screen as JSON'
complete -c dartel -n '__dartel_command read' -l visible -d 'Print the rows that the tab shows'
complete -c dartel -n '__dartel_command read' -l selection -d 'Print the selected text'
complete -c dartel -n '__dartel_command screenshot; and not __dartel_needs_id' -F
complete -c dartel -n '__dartel_command send' -l keys -d 'Press the keys that the words name'
complete -c dartel -n '__dartel_command send' -l paste -d 'Paste the text instead of typing it'
complete -c dartel -n '__dartel_command send' -l enter -d 'Press Enter after the text'
complete -c dartel -n '__dartel_command open' -l background -d 'Keep the active tab'
complete -c dartel -n '__dartel_command open' -l cwd -x -a '(__fish_complete_directories)' -d 'Start the tab in DIR'
complete -c dartel -n '__dartel_command open' -xa '(__fish_complete_subcommand --fcs-skip=2 -- --cwd --socket)'
complete -c dartel -n '__dartel_command split' -l below -d 'Open the pane below'
complete -c dartel -n '__dartel_command split' -l background -d 'Keep the focus of the tab'
complete -c dartel -n '__dartel_command split' -l cwd -x -a '(__fish_complete_directories)' -d 'Start the pane in DIR'
complete -c dartel -n '__dartel_command split; and not __dartel_needs_id' -xa '(__fish_complete_subcommand --fcs-skip=3 -- --cwd --socket)'
complete -c dartel -n '__dartel_command run; and not __dartel_needs_id' -xa '(__fish_complete_subcommand --fcs-skip=3 -- --timeout --socket)'
complete -c dartel -n '__dartel_command wait' -l text -x -d 'Wait until TEXT is printed'
complete -c dartel -n '__dartel_command wait' -l idle -x -d 'Wait until no output has come for SECONDS'
complete -c dartel -n '__dartel_command wait' -l password -d 'Wait until a program reads a password'
complete -c dartel -n '__dartel_command run wait' -l timeout -x -d 'Stop waiting after SECONDS'
