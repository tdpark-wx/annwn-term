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
To start at login, add `annwn` to `~/.config/autostart/`.

## Tabs

- `Ctrl+Shift+T`: new tab
- `Ctrl+PgUp` / `Ctrl+PgDn`: previous / next tab (wraps around)

The tab bar appears once there is more than one tab. A tab closes when its shell exits; closing the last one hides the window and opens a fresh tab.

## Config

`~/.config/annwn/config.yaml` (created on first run, re-read every time the window is shown):

    height_percent: 40   # of monitor height
    width_percent: 100
    shell: ''            # empty = $SHELL
    font: ''             # e.g. "Monospace 12"
    scrollback: 10000
    opacity: 1.0         # background only, 0.0-1.0; needs a compositor (GNOME has one)
