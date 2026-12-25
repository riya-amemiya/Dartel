# Platform differences

| Concern | Apple Silicon macOS | Linux on x86_64 and aarch64 |
| --- | --- | --- |
| Printable ASCII scan | NEON | SSE2 on x86_64, NEON on aarch64 |
| wgpu backend | Metal | Vulkan or GLES |
| Default font family | Menlo, then Monaco | DejaVu Sans Mono, then Liberation Mono |
| System font directories | `/Library/Fonts`, `/System/Library/Fonts`, the font assets under `/System/Library/AssetsV2`, `/Network/Library/Fonts`, and `~/Library/Fonts` | The `dir` elements of the fontconfig files, or `/usr/share/fonts`, `/usr/local/share/fonts`, `~/.fonts`, and `~/.local/share/fonts` when they name none |
| Monospace family after the default ones | Courier New | The first family of the last `monospace` alias of the fontconfig files, or Courier New |
| Clipboard, on the `dartel-clipboard` thread | `pbpaste`, `pbcopy`, both with `LC_ALL=en_US.UTF-8` | `wl-paste` and `wl-copy`, then `xclip` |
| Primary selection | None | Set when a selection ends, through `wl-copy --primary`, then `xclip -selection primary`, and pasted with the middle button |
| `LANG` of the shell without any locale variable, in English | `en_US.UTF-8` | Left unset |
| Default shortcut modifier | Command | Ctrl+Shift |
| Default full screen shortcut | Control+Command+F | Ctrl+Shift+F11 |
| Link click modifier | Command | Ctrl+Shift |
| Opener for links | `open` | `xdg-open` |
| Context menu | A `muda` menu through `show_context_menu_for_nsview` | Drawn by `Scene::compose_popup` |
| Meta key | The Option keys that `keyboard.option-as-meta` names, the left one by default | Alt, whatever `keyboard.option-as-meta` names |
| Rectangle selection modifier | Option | Alt |
| Secure Keyboard Entry | Secure Input of Carbon while Dartel is active | The action does nothing and the command palette leaves it out |
| Start of a shell after the first one while no helper waits | `fork` of the process | A `dartel-start` of its own when one lies beside the executable |
| Helper that starts a shell when no `dartel-start` lies beside the executable | The path of the running executable | `/proc/self/exe` |
| Default shell without `SHELL` | `/bin/zsh` | `/bin/sh` |
| Search workers | At most 6 | All available cores |
