autoload -Uz add-zsh-hook

__dartel_precmd() {
  local code=$?
  if [[ -n $__dartel_running ]]; then
    __dartel_running=
    printf '\e]133;D;%s\a' "$code"
  fi
  if [[ $PWD != "$__dartel_directory" ]]; then
    __dartel_directory=$PWD
    __dartel_location
  fi
  [[ $PS1 == *$'\e]133;B\a'* ]] || PS1+=$'%{\e]133;B\a%}'
  printf '\e]133;A;cl=m\a'
}

__dartel_preexec() {
  emulate -L zsh
  setopt extendedglob nomultibyte
  __dartel_running=1
  printf '\e]133;C;cmdline_url=%s\a' "${1//(#m)[^A-Za-z0-9\/._~-]/%${(l:2::0:)$(([##16]#MATCH))}}"
}

__dartel_location() {
  emulate -L zsh
  setopt extendedglob nomultibyte
  printf '\e]7;file://%s%s\a' "$HOST" "${PWD//(#m)[^A-Za-z0-9\/._~-]/%${(l:2::0:)$(([##16]#MATCH))}}"
}

add-zsh-hook precmd __dartel_precmd
add-zsh-hook preexec __dartel_preexec

__dartel_tabs() {
  local line title
  local -a fields tabs
  for line in ${(f)"$("$DARTEL_BIN" list 2>/dev/null)"}; do
    fields=("${(@ps:\t:)line}")
    title=${fields[7]:-$fields[6]}
    tabs+=("$fields[1]:${title//:/\\:}")
  done
  _describe -t tabs tab tabs
}

__dartel_complete() {
  local curcontext=$curcontext state state_descr line
  local -A opt_args
  local -a commands help socket mux
  commands=(
    'config:Save the settings to a TOML file, or load one'
    'shell:Print the shell integration script'
    'icat:Show image files'
    'show-key:Print the bytes that each key sends'
    'record:Save what a shell prints to a file'
    'replay:Play a recording'
    'clipboard:Copy to or paste from the clipboard'
    'grep:Search files for a pattern'
    'mux:Run shells in sessions with windows and panes'
    'find:List files whose names match a pattern'
    'key:Print the public key of this machine'
    'serve:Host shells of this machine for the remote mode'
    'list:Print the tabs of every window'
    'stats:Print what Dartel and the programs in its tabs cost, every second'
    'read:Print the text of a tab'
    'history:Print the commands that ran in a tab'
    'screenshot:Save a tab to a PNG file'
    'send:Type text into a tab'
    'open:Open a tab'
    'split:Split a tab into panes'
    'run:Run a command in a tab and print its output'
    'wait:Wait until the command in a tab ends or a condition holds'
    'focus:Bring a tab to the front'
    'close:Close a tab'
    'title:Set the title of a tab'
    'connect:Open a tab on a shell of another machine'
  )
  help=('--help[Print the help]')
  socket=($help '--socket[Talk to the control socket at PATH]:socket:_files')
  mux=($help '1:action:(new attach list kill open read send wait)')
  _arguments -C $help '--version[Print the version]' '1: :->command' '*:: :->argument' && return
  case $state in
    command) _describe -t commands 'dartel command' commands ;;
    argument)
      case $words[1] in
        config) _arguments $help '1:action:(save load)' '2:file:_files' ;;
        shell) _arguments $help '1:shell:(zsh bash fish)' ;;
        icat) _arguments $help '*:image:_files' ;;
        show-key) _arguments $help '--kitty[Show each key in the kitty keyboard protocol]' ;;
        record) _arguments $help '1:recording:_files' '*:::command:_normal' ;;
        replay)
          _arguments $help '--speed[Divide every pause by N]:N: ' \
            '--idle[Cut every pause to at most SECONDS]:seconds: ' '1:recording:_files'
          ;;
        clipboard) _arguments $help '1:action:(copy paste)' ;;
        mux)
          case $words[2] in
            open)
              _arguments -S $mux '--name[Name the session NAME]:name: ' \
                '--cwd[Start the shell in DIR]:directory:_directories' '*:::command:_normal'
              ;;
            read)
              _arguments $mux '(--output)--lines[Print the last N rows]:N: ' \
                '(--lines)--output[Print the output of the last command]' '2:session: '
              ;;
            send)
              _arguments -S $mux '--enter[Add a carriage return after the text]' \
                '2:session: ' '*:text: '
              ;;
            wait) _arguments $mux '--timeout[Stop waiting after SECONDS]:seconds: ' '2:session: ' ;;
            *) _arguments $mux '2:session: ' ;;
          esac
          ;;
        key) _arguments $help ;;
        serve)
          _arguments $help '(1)--foreground[Run the host in this process]' \
            '1:action:(stop allow install)' '2:key: ' '3:name: '
          ;;
        grep)
          _arguments -S $help '-i[Ignore case]' '-F[Take the pattern as a fixed string]' \
            '1:pattern: ' '*:path:_files'
          ;;
        find) _arguments $help '1:pattern: ' '*:path:_files' ;;
        list|stats) _arguments $socket ;;
        read)
          _arguments $socket \
            '(--since --output --command --json --visible --selection)--lines[Print the last N rows]:N: ' \
            '(--since --output --command --json --visible --selection)--position[Print the position of the tab before the text]' \
            '(--lines --position --output --command --json --visible --selection)--since[Print only the lines written after POSITION]:position: ' \
            '(--lines --position --since --command --json --visible --selection)--output[Print the output of the last command]' \
            '(--lines --position --since --output --command --visible --selection)--json[Print the screen as JSON]' \
            '(--lines --position --since --output --command --json --selection)--visible[Print the rows that the tab shows]' \
            '(--lines --position --since --output --command --json --visible)--selection[Print the selected text]' \
            '(--lines --position --since --output --json --visible --selection)--command[Print the output of command N of history]:N: ' \
            '1:tab:__dartel_tabs'
          ;;
        screenshot) _arguments $socket '1:tab:__dartel_tabs' '2:image:_files' ;;
        send)
          _arguments -S $socket '--enter[Press Enter after the text]' \
            '(--paste)--keys[Press the keys that the words name]' \
            '(--keys)--paste[Paste the text instead of typing it]' \
            '1:tab:__dartel_tabs' '*:text: '
          ;;
        open)
          _arguments -S $socket '--background[Keep the active tab]' \
            '--cwd[Start the tab in DIR]:directory:_directories' '*:::command:_normal'
          ;;
        split)
          _arguments -S $socket '--below[Open the pane below]' \
            '--background[Keep the focus on its pane]' \
            '--cwd[Start the pane in DIR]:directory:_directories' '1:tab:__dartel_tabs' '*:::command:_normal'
          ;;
        run)
          _arguments -S $socket '--timeout[Stop waiting after SECONDS]:seconds: ' \
            '1:tab:__dartel_tabs' '*:::command:_normal'
          ;;
        wait)
          _arguments $socket '--text[Wait until TEXT is printed]:text: ' \
            '--idle[Wait until no output has come for SECONDS]:seconds: ' \
            '--password[Wait until a program reads a password]' \
            '--timeout[Stop waiting after SECONDS]:seconds: ' \
            '1:tab:__dartel_tabs'
          ;;
        history|focus|close) _arguments $socket '1:tab:__dartel_tabs' ;;
        title) _arguments -S $socket '1:tab:__dartel_tabs' '*:title: ' ;;
        connect) _arguments $socket '1:host:_hosts' ;;
      esac
      ;;
  esac
}

(( $+functions[compdef] )) && compdef __dartel_complete dartel '$DARTEL_BIN' '"$DARTEL_BIN"'
