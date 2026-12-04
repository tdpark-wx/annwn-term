# annwn

A minimal guake-style drop-down terminal for GNOME/Wayland (Rust + GTK4 + VTE).
It runs through XWayland so it can dock itself at the top of the screen.

## Build

Requires `libgtk-4-dev libvte-2.91-gtk4-dev libx11-dev` (Ubuntu 24.04):

    cargo build --release

## Use

    annwn            # start (shows the terminal); running again toggles it
    annwn-toggle     # toggle over D-Bus (starts annwn if not running)
    annwn-next-monitor  # move annwn to the next monitor (left to right, wraps) and show it

Raw D-Bus equivalent (`toggle`, `show`, `hide`, `next-monitor` actions):

    gdbus call --session --dest org.annwn.Terminal --object-path /org/annwn/Terminal \
      --method org.gtk.Actions.Activate toggle [] {}

Bind `annwn-toggle` to a key in GNOME Settings → Keyboard → Custom Shortcuts.
Run `./install.sh` once to install the icon (`assets/annwn.svg`, a white stag with branching antlers; `assets/annwn-tree.svg` is an alternate) and a desktop entry under `~/.local/share`, so GNOME shows the annwn icon. Note the desktop entry launches the binary directly; if it needs extra library paths (as with `run.sh`), use a wrapper in `Exec=`.

To start at login, add `annwn` to `~/.config/autostart/`.

## Tabs

- `Ctrl+Shift+T`: new tab
- `Ctrl+PgUp` / `Ctrl+PgDn`: previous / next tab (wraps around)

The tab bar is always visible (at the bottom in the dropdown, at the top in free windows). A tab closes when its shell exits; closing the last one in the dropdown hides it and opens a fresh tab.

### Detaching

Drag a tab off the tab bar to turn it into a free-standing window (shell and scrollback survive). Drag a tab onto any annwn tab bar to re-attach it. A free window closes when its last tab leaves or exits.

### Standalone mode

`annwn-mode` (same D-Bus mechanism as `annwn-toggle`) turns the whole dropdown into a normal decorated, resizable, centered window, and back. `annwn-toggle` still shows/hides it; `annwn-next-monitor` does nothing in this mode.

## Config

`~/.config/annwn/config.yaml` (created on first run, re-read every time the window is shown):

    height_percent: 40   # of monitor height
    width_percent: 100
    shell: ''            # empty = $SHELL
    font: ''             # e.g. "Monospace 12"
    scrollback: 10000
    opacity: 1.0         # background only, 0.0-1.0; needs a compositor (GNOME has one)
    window_width: 1000   # size of free / standalone windows
    window_height: 600
    copy_paste: standard # standard | smart | swap
