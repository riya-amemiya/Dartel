# Application Icon

`crates/app/dartel/macos/icon.svg` is the drawing. `icon.png` is its 1024 px
rendering, and the release workflow builds `Dartel.icns` from it. After
editing the drawing, render it again with headless Chromium so the corners
stay transparent:

```sh
chromium --headless --no-sandbox --hide-scrollbars --default-background-color=00000000 --window-size=1024,1024 --screenshot=crates/app/dartel/macos/icon.png "file://$PWD/crates/app/dartel/macos/icon.svg"
```
