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
  [[ $PS1 == *'\e]133;B\a'* ]] || PS1+='\[\e]133;B\a\]'
  printf '\e]133;A;cl=m\a'
}

__dartel_location() {
  local LC_ALL=C
  local encoded= character index
  for (( index = 0; index < ${#PWD}; index++ )); do
    character=${PWD:index:1}
    case $character in
      [A-Za-z0-9/._~-]) encoded+=$character ;;
      *) printf -v character '%%%02X' "'$character"; encoded+=$character ;;
    esac
  done
  printf '\e]7;file://%s%s\a' "$HOSTNAME" "$encoded"
}

if [[ $PROMPT_COMMAND != *__dartel_precmd* ]]; then
  PROMPT_COMMAND=__dartel_precmd${PROMPT_COMMAND:+$'\n'$PROMPT_COMMAND}
fi

if [[ $PS0 != *__dartel_running* ]]; then
  PS0='${PS0:0:(__dartel_running=1)*0}\e]133;C\a'$PS0
fi

__dartel_tabs() {
  local line
  "$DARTEL_BIN" list 2>/dev/null | while IFS= read -r line; do
    printf '%s\n' "${line%%$'\t'*}"
  done
}

__dartel_needs_id() {
  local index=2
  while (( index < COMP_CWORD )); do
    case ${COMP_WORDS[index]} in
      --socket|--cwd|--lines|--since|--command|--timeout|--text|--idle) (( index += 2 )) ;;
      --*) (( index += 1 )) ;;
      *) return 1 ;;
    esac
  done
}

__dartel_complete() {
  local current=${COMP_WORDS[COMP_CWORD]} words=
  case ${COMP_WORDS[COMP_CWORD-1]} in
    --socket|--cwd|--lines|--since|--command|--timeout|--text|--speed|--idle|--name) return ;;
  esac
  if (( COMP_CWORD == 1 )); then
    words='config shell icat show-key record replay clipboard grep mux find key serve list stats read history screenshot send open split run wait focus close title connect --help --version'
  elif [[ $current == -* ]]; then
    case ${COMP_WORDS[1]} in
      config|shell|icat|clipboard|key|find) words='--help' ;;
      mux)
        case ${COMP_WORDS[2]} in
          open) words='--name --cwd --help' ;;
          read) words='--lines --output --help' ;;
          send) words='--enter --help' ;;
          wait) words='--timeout --help' ;;
          *) words='--help' ;;
        esac
        ;;
      serve) (( COMP_CWORD == 2 )) && words='--foreground --help' || words='--help' ;;
      show-key) words='--kitty --help' ;;
      record) (( COMP_CWORD == 2 )) && words='--help' ;;
      replay) words='--speed --idle --help' ;;
      grep) words='-i -F --help' ;;
      read) words='--lines --position --since --output --command --json --visible --selection --socket --help' ;;
      list|stats|history|screenshot|focus|close|title|connect) words='--socket --help' ;;
      send) words='--keys --paste --enter --socket --help' ;;
      open) words='--background --cwd --socket --help' ;;
      split) words='--below --background --cwd --socket --help' ;;
      run) words='--timeout --socket --help' ;;
      wait) words='--text --idle --password --timeout --socket --help' ;;
    esac
  else
    case ${COMP_WORDS[1]} in
      config) (( COMP_CWORD == 2 )) && words='save load' ;;
      shell) (( COMP_CWORD == 2 )) && words='zsh bash fish' ;;
      clipboard) (( COMP_CWORD == 2 )) && words='copy paste' ;;
      mux) (( COMP_CWORD == 2 )) && words='new attach list kill open read send wait' ;;
      serve) (( COMP_CWORD == 2 )) && words='stop allow install' ;;
      record)
        if (( COMP_CWORD == 3 )); then
          COMPREPLY=($(compgen -c -- "$current"))
          return
        fi
        ;;
      read|history|screenshot|send|split|run|wait|focus|close|title) __dartel_needs_id && words=$(__dartel_tabs) ;;
      connect) words=$(compgen -A hostname) ;;
    esac
  fi
  COMPREPLY=($(compgen -W "$words" -- "$current"))
}

complete -F __dartel_complete -o bashdefault -o default dartel '$DARTEL_BIN' '"$DARTEL_BIN"'
