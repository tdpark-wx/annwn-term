mod config;
mod x11;

use config::Config;
use gdk4_x11::X11Surface;
use gtk4::prelude::*;
use gtk4::{gdk, gio, glib, Application, ApplicationWindow, Label, Notebook};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use vte4::{PtyFlags, Terminal, TerminalExt, TerminalExtManual};

const APP_ID: &str = "org.annwn.Terminal";

thread_local! {
    // Monitor index (left-to-right order) chosen via `next-monitor`; None = first monitor.
    static PINNED_MONITOR: Cell<Option<usize>> = const { Cell::new(None) };
    // True when the main window acts as a normal window instead of a dropdown.
    static STANDALONE: Cell<bool> = const { Cell::new(false) };
    // Set on a mode switch so the next standalone show applies the configured size/position.
    static RELAYOUT: Cell<bool> = const { Cell::new(false) };
}

type WindowSlot = Rc<RefCell<Option<ApplicationWindow>>>;

fn main() -> glib::ExitCode {
    // GNOME's Wayland compositor has no layer-shell; XWayland lets us position the window.
    // SAFETY: called before any other threads are started.
    unsafe { std::env::set_var("GDK_BACKEND", "x11") };

    let app = Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| {
        install_css();
        gtk4::Window::set_default_icon_name("annwn");
    });
    let slot: WindowSlot = Rc::new(RefCell::new(None));

    let toggle = gio::SimpleAction::new("toggle", None);
    let show = gio::SimpleAction::new("show", None);
    let hide = gio::SimpleAction::new("hide", None);
    let next_monitor = gio::SimpleAction::new("next-monitor", None);
    let toggle_mode = gio::SimpleAction::new("toggle-mode", None);
    app.add_action(&toggle_mode);
    app.add_action(&next_monitor);
    app.add_action(&toggle);
    app.add_action(&show);
    app.add_action(&hide);

    {
        let (app, slot) = (app.clone(), slot.clone());
        toggle.connect_activate(move |_, _| {
            let win = get_window(&app, &slot);
            if win.is_visible() {
                win.set_visible(false)
            } else {
                show_window(&win)
            }
        });
    }
    {
        let (app, slot) = (app.clone(), slot.clone());
        show.connect_activate(move |_, _| show_window(&get_window(&app, &slot)));
    }
    {
        let (app, slot) = (app.clone(), slot.clone());
        hide.connect_activate(move |_, _| get_window(&app, &slot).set_visible(false));
    }
    {
        let (app, slot) = (app.clone(), slot.clone());
        toggle_mode.connect_activate(move |_, _| {
            let win = get_window(&app, &slot);
            // Unmap first so window hints (decorations, always-on-top) are re-applied on map.
            win.set_visible(false);
            STANDALONE.with(|m| m.set(!m.get()));
            RELAYOUT.with(|r| r.set(true));
            show_window(&win);
        });
    }
    {
        let (app, slot) = (app.clone(), slot.clone());
        next_monitor.connect_activate(move |_, _| {
            if STANDALONE.with(|m| m.get()) {
                return;
            }
            let n = sorted_monitors().len();
            if n > 0 {
                let cur = PINNED_MONITOR.with(|p| p.get()).unwrap_or(0);
                PINNED_MONITOR.with(|p| p.set(Some((cur + 1) % n)));
            }
            // Re-show so the window is repositioned on the new monitor.
            show_window(&get_window(&app, &slot));
        });
    }
    {
        // Launching annwn again (or `annwn-toggle` when not running) shows the terminal.
        let slot = slot.clone();
        app.connect_activate(move |app| {
            let win = get_window(app, &slot);
            if !win.is_visible() {
                show_window(&win);
            }
        });
    }

    let _hold = app.hold();
    app.run()
}

// Let the terminal's own background alpha show through the containers.
fn install_css() {
    let provider = gtk4::CssProvider::new();
    provider.load_from_data(
        "window.annwn, window.annwn notebook, window.annwn notebook * \
            { background: transparent; box-shadow: none; border: none; outline: none; }
         window.annwn notebook > header { background: #11121c; }
         window.annwn tab { padding: 3px 12px; color: #9aa0b4; background: #11121c; }
         window.annwn tab:checked { background: #2c2f45; color: #fff; }",
    );
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn apply_opacity(term: &Terminal, cfg: &Config) {
    term.set_color_background(&gdk::RGBA::new(0.0, 0.0, 0.0, cfg.opacity as f32));
}

fn get_window(app: &Application, slot: &WindowSlot) -> ApplicationWindow {
    if let Some(w) = slot.borrow().as_ref() {
        return w.clone();
    }
    let w = build_window(app);
    *slot.borrow_mut() = Some(w.clone());
    w
}

fn make_notebook(app: &Application, tab_pos: gtk4::PositionType) -> Notebook {
    let notebook = Notebook::new();
    notebook.set_tab_pos(tab_pos);
    notebook.set_scrollable(true);
    // Always visible so tabs can be dragged out and back in.
    notebook.set_show_tabs(true);
    notebook.set_group_name(Some("annwn"));

    // Keep keyboard focus on the visible terminal after any tab change.
    notebook.connect_switch_page(|_, page, _| {
        let page = page.clone();
        glib::idle_add_local_once(move || {
            page.grab_focus();
        });
    });

    notebook.connect_page_removed(|nb, _, _| {
        if nb.n_pages() == 0 {
            let nb = nb.clone();
            glib::idle_add_local_once(move || on_notebook_empty(&nb));
        }
    });

    let app = app.clone();
    notebook.connect_create_window(move |src, page| {
        // GTK 4.14 never resets the source notebook's drag state when a tab is dropped on
        // empty space, which stops its current tab from being drawn. Swap in a fresh notebook.
        let src = src.clone();
        let app2 = app.clone();
        glib::idle_add_local_once(move || refresh_notebook(&app2, &src));
        detach_to_window(&app, page)
    });
    notebook
}

/// Replaces `old` in its window with a fresh notebook holding the same tabs.
fn refresh_notebook(app: &Application, old: &Notebook) {
    let Some(window) = old.root().and_downcast::<ApplicationWindow>() else {
        return;
    };
    let fresh = make_notebook(app, old.tab_pos());
    let current = old.current_page();
    while old.n_pages() > 0 {
        let Some(child) = old.nth_page(Some(0)) else { break };
        let label = old.tab_label(&child);
        old.remove_page(Some(0));
        fresh.append_page(&child, label.as_ref());
        fresh.set_tab_reorderable(&child, true);
        fresh.set_tab_detachable(&child, true);
    }
    window.set_child(Some(&fresh));
    if let Some(i) = current.filter(|i| *i < fresh.n_pages()) {
        fresh.set_current_page(Some(i));
    }
    if fresh.n_pages() == 0 {
        on_notebook_empty(&fresh);
    }
    focus_terminal(&window);
}

fn is_main(window: &ApplicationWindow) -> bool {
    window.has_css_class("annwn-main")
}

/// The main window always keeps a tab; detached windows go away with their last tab.
fn on_notebook_empty(nb: &Notebook) {
    if nb.n_pages() != 0 {
        return;
    }
    let Some(window) = nb.root().and_downcast::<ApplicationWindow>() else {
        return;
    };
    if is_main(&window) {
        new_tab(nb);
    } else {
        window.close();
    }
}

fn xid_of(window: &ApplicationWindow) -> Option<u32> {
    window
        .surface()
        .and_then(|s| s.downcast::<X11Surface>().ok())
        .map(|s| s.xid() as u32)
}

/// Called when a tab is dropped outside any tab bar: put it in a new free-standing window.
fn detach_to_window(app: &Application, _page: &gtk4::Widget) -> Option<Notebook> {
    let cfg = Config::load();
    let notebook = make_notebook(app, gtk4::PositionType::Top);
    let window = ApplicationWindow::builder()
        .application(app)
        .title("annwn")
        .default_width(cfg.window_width as i32)
        .default_height(cfg.window_height as i32)
        .child(&notebook)
        .build();
    window.add_css_class("annwn");
    attach_shortcuts(&window);

    WidgetExt::realize(&window);
    let pos = x11::pointer().map(|(x, y)| (x - 80, y - 20));
    let xid = xid_of(&window);
    if let (Some(xid), Some(pos)) = (xid, pos) {
        let _ = x11::configure(xid, Some(pos), None);
        window.present();
        // Window managers may apply their own placement on map; reassert afterwards.
        glib::timeout_add_local_once(std::time::Duration::from_millis(50), move || {
            let _ = x11::configure(xid, Some(pos), None);
        });
    } else {
        window.present();
    }
    Some(notebook)
}

fn build_window(app: &Application) -> ApplicationWindow {
    // Tabs sit at the bottom of the dropdown, away from the screen edge it hangs from.
    let notebook = make_notebook(app, gtk4::PositionType::Bottom);
    let window = ApplicationWindow::builder()
        .application(app)
        .title("annwn")
        .decorated(false)
        .child(&notebook)
        .build();
    window.set_hide_on_close(true);
    window.add_css_class("annwn");
    window.add_css_class("annwn-main");
    attach_shortcuts(&window);
    new_tab(&notebook);
    window
}

fn attach_shortcuts(window: &ApplicationWindow) {
    let controller = gtk4::ShortcutController::new();
    controller.set_scope(gtk4::ShortcutScope::Local);
    controller.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let add = |trigger: &str, f: Box<dyn Fn(&Notebook) + 'static>| {
        // The window's notebook can be swapped out, so resolve it on each key press.
        let win = window.downgrade();
        let action = gtk4::CallbackAction::new(move |_, _| {
            if let Some(nb) = win
                .upgrade()
                .and_then(|w| w.child())
                .and_downcast::<Notebook>()
            {
                f(&nb);
            }
            glib::Propagation::Stop
        });
        controller.add_shortcut(gtk4::Shortcut::new(
            gtk4::ShortcutTrigger::parse_string(trigger),
            Some(action),
        ));
    };
    add("<Control><Shift>t", Box::new(new_tab));
    add(
        "<Control>Page_Down",
        Box::new(|nb| {
            let n = nb.n_pages();
            if n > 0 {
                nb.set_current_page(Some((nb.current_page().unwrap_or(0) + 1) % n));
            }
        }),
    );
    add(
        "<Control>Page_Up",
        Box::new(|nb| {
            let n = nb.n_pages();
            if n > 0 {
                nb.set_current_page(Some((nb.current_page().unwrap_or(0) + n - 1) % n));
            }
        }),
    );
    window.add_controller(controller);
}

fn new_tab(notebook: &Notebook) {
    let cfg = Config::load();
    let term = Terminal::new();
    term.set_scrollback_lines(cfg.scrollback as i64);
    term.set_hexpand(true);
    term.set_vexpand(true);
    if !cfg.font.is_empty() {
        term.set_font(Some(&gtk4::pango::FontDescription::from_string(&cfg.font)));
    }

    apply_opacity(&term, &cfg);

    let label = Label::new(Some("shell"));
    let page = notebook.append_page(&term, Some(&label));
    notebook.set_tab_reorderable(&term, true);
    notebook.set_tab_detachable(&term, true);
    notebook.set_current_page(Some(page));

    install_copy_paste(&term, &cfg.copy_paste);
    let pid = spawn_shell(&term, &cfg);
    // The tab may have moved to another window, so look up its current notebook on exit.
    term.connect_child_exited(move |t, _| {
        let Some(nb) = gtk4::prelude::WidgetExt::ancestor(t, Notebook::static_type())
            .and_downcast::<Notebook>()
        else {
            return;
        };
        if let Some(i) = nb.page_num(t) {
            nb.remove_page(Some(i));
        }
        if nb.n_pages() == 0 {
            if let Some(win) = nb.root().and_downcast::<ApplicationWindow>() {
                if is_main(&win) {
                    win.set_visible(false);
                }
            }
        }
    });
    // Name priority: manual rename > terminal title > working directory > "shell".
    let custom: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let refresh = {
        let (label, custom, pid) = (label.clone(), custom.clone(), pid.clone());
        move |t: &Terminal| {
            let name = custom.borrow().clone().filter(|n| !n.is_empty()).or_else(|| {
                t.window_title()
                    .map(|s| s.to_string())
                    .filter(|s| !s.is_empty())
            }).or_else(|| {
                let cwd = std::fs::read_link(format!("/proc/{}/cwd", pid.get())).ok()?;
                let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
                if home.as_deref() == Some(cwd.as_path()) {
                    return Some("~".to_string());
                }
                Some(cwd.file_name()?.to_string_lossy().into_owned())
            });
            let name = name.as_deref().unwrap_or("shell");
            // Truncate by hand: an ellipsizing label gets squeezed to its minimum width in tabs.
            let shown: String = if name.chars().count() > 24 {
                name.chars().take(23).chain(['…']).collect()
            } else {
                name.to_string()
            };
            if label.text() == shown {
                return;
            }
            label.set_text(&shown);
            if let Some(nb) = gtk4::prelude::WidgetExt::ancestor(&label, Notebook::static_type()) {
                nb.queue_resize();
            }
        }
    };
    {
        let r1 = refresh.clone();
        term.connect_window_title_changed(move |t| r1(t));
        let r2 = refresh.clone();
        term.connect_current_directory_uri_notify(move |t| r2(t));
        // Shells without OSC 7 / title integration: poll the shell's cwd.
        let weak = term.downgrade();
        let refresh = refresh.clone();
        glib::timeout_add_seconds_local(1, move || match weak.upgrade() {
            Some(t) => {
                refresh(&t);
                glib::ControlFlow::Continue
            }
            None => glib::ControlFlow::Break,
        });
    }

    // Double-click the tab label to rename; an empty name restores auto-naming.
    let click = gtk4::GestureClick::new();
    click.connect_pressed({
        let (label, custom, term) = (label.clone(), custom.clone(), term.clone());
        move |g, n, _, _| {
            if n != 2 {
                return;
            }
            g.set_state(gtk4::EventSequenceState::Claimed);
            let pop = gtk4::Popover::new();
            let entry = gtk4::Entry::new();
            entry.set_text(&label.text());
            pop.set_child(Some(&entry));
            pop.set_parent(&label);
            let (custom, term, pop2) = (custom.clone(), term.clone(), pop.clone());
            let refresh = refresh.clone();
            entry.connect_activate(move |e| {
                let text = e.text().trim().to_string();
                *custom.borrow_mut() = if text.is_empty() { None } else { Some(text) };
                refresh(&term);
                pop2.popdown();
                term.grab_focus();
            });
            pop.connect_closed(|p| p.unparent());
            pop.popup();
            entry.grab_focus();
        }
    });
    label.add_controller(click);
}

fn install_copy_paste(term: &Terminal, mode: &str) {
    let mode = mode.to_string();
    let keys = gtk4::EventControllerKey::new();
    keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
    keys.connect_key_pressed(move |ctl, key, _, state| {
        let mods = state
            & (gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::SHIFT_MASK
                | gdk::ModifierType::ALT_MASK
                | gdk::ModifierType::SUPER_MASK);
        let ctrl = gdk::ModifierType::CONTROL_MASK;
        let ctrl_shift = ctrl | gdk::ModifierType::SHIFT_MASK;
        let Some(term) = ctl.widget().and_downcast::<Terminal>() else {
            return glib::Propagation::Proceed;
        };
        let (copy, paste) = (key.to_lower() == gdk::Key::c, key.to_lower() == gdk::Key::v);
        if !copy && !paste {
            return glib::Propagation::Proceed;
        }
        let do_copy = |t: &Terminal| t.copy_clipboard_format(vte4::Format::Text);
        let do_paste = |t: &Terminal| t.paste_clipboard();
        let handled = match (mode.as_str(), mods) {
            (_, m) if m == ctrl_shift && mode != "swap" => {
                if copy { do_copy(&term) } else { do_paste(&term) }
                true
            }
            ("smart", m) if m == ctrl => {
                if paste {
                    do_paste(&term);
                    true
                } else if term.has_selection() {
                    do_copy(&term);
                    true
                } else {
                    false
                }
            }
            ("swap", m) if m == ctrl => {
                if copy { do_copy(&term) } else { do_paste(&term) }
                true
            }
            ("swap", m) if m == ctrl_shift => {
                term.feed_child(if copy { &[0x03] } else { &[0x16] });
                true
            }
            _ => false,
        };
        if handled { glib::Propagation::Stop } else { glib::Propagation::Proceed }
    });
    term.add_controller(keys);
}

fn spawn_shell(term: &Terminal, cfg: &Config) -> Rc<Cell<i32>> {
    let pid = Rc::new(Cell::new(0));
    let pid_out = pid.clone();
    let shell = if cfg.shell.is_empty() {
        std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into())
    } else {
        cfg.shell.clone()
    };
    let home = std::env::var("HOME").ok();
    term.spawn_async(
        PtyFlags::DEFAULT,
        home.as_deref(),
        &[shell.as_str()],
        &[],
        glib::SpawnFlags::DEFAULT,
        || {},
        -1,
        gio::Cancellable::NONE,
        move |res| match res {
            Ok(p) => pid.set(p.0),
            Err(e) => eprintln!("annwn: failed to spawn shell: {e}"),
        },
    );
    pid_out
}

/// Monitors ordered left-to-right, then top-to-bottom.
fn sorted_monitors() -> Vec<gdk::Monitor> {
    let Some(display) = gdk::Display::default() else {
        return Vec::new();
    };
    let list = display.monitors();
    let mut v: Vec<gdk::Monitor> = (0..list.n_items())
        .filter_map(|i| list.item(i).and_then(|m| m.downcast::<gdk::Monitor>().ok()))
        .collect();
    v.sort_by_key(|m| {
        let g = m.geometry();
        (g.x(), g.y())
    });
    v
}

fn show_window(window: &ApplicationWindow) {
    // Re-read settings on every show so config edits apply without restart.
    let cfg = Config::load();
    if let Some(nb) = window.child().and_then(|c| c.downcast::<Notebook>().ok()) {
        for i in 0..nb.n_pages() {
            if let Some(term) = nb.nth_page(Some(i)).and_then(|p| p.downcast::<Terminal>().ok()) {
                apply_opacity(&term, &cfg);
            }
        }
    }

    let monitors = sorted_monitors();
    let monitor = PINNED_MONITOR
        .with(|p| p.get())
        .and_then(|i| monitors.get(i))
        .or_else(|| monitors.first());
    let (mx, my, mw, mh, scale) = match monitor {
        Some(m) => {
            let g = m.geometry();
            (g.x(), g.y(), g.width(), g.height(), m.scale_factor())
        }
        None => (0, 0, 1920, 1080, 1),
    };

    if STANDALONE.with(|m| m.get()) {
        show_standalone(window, &cfg, (mx, my, mw, mh, scale));
    } else {
        show_dropdown(window, &cfg, (mx, my, mw, mh, scale));
    }
    focus_terminal(window);
}

fn show_standalone(window: &ApplicationWindow, cfg: &Config, mon: (i32, i32, i32, i32, i32)) {
    let (mx, my, mw, mh, scale) = mon;
    let relayout = RELAYOUT.with(|r| r.replace(false));
    window.set_decorated(true);
    window.set_resizable(true);
    window.set_size_request(-1, -1);
    let (w, h) = (cfg.window_width as i32, cfg.window_height as i32);
    if relayout {
        window.set_default_size(w, h);
    }
    WidgetExt::realize(window);
    let xid = xid_of(window);
    if let Some(xid) = xid {
        let _ = x11::clear_state(xid);
    }
    window.present();
    if let (true, Some(xid)) = (relayout, xid) {
        let pos = (mx + (mw - w) / 2, my + (mh - h) / 2);
        let apply = move || {
            let _ = x11::configure(
                xid,
                Some((pos.0 * scale, pos.1 * scale)),
                Some(((w * scale) as u32, (h * scale) as u32)),
            );
        };
        apply();
        glib::timeout_add_local_once(std::time::Duration::from_millis(50), apply);
    }
}

fn show_dropdown(window: &ApplicationWindow, cfg: &Config, mon: (i32, i32, i32, i32, i32)) {
    let (mx, my, mw, mh, scale) = mon;
    let w = (mw * cfg.width_percent as i32 / 100).max(100);
    let h = (mh * cfg.height_percent as i32 / 100).max(50);
    let x = mx + (mw - w) / 2;

    window.set_decorated(false);
    window.set_default_size(w, h);
    window.set_resizable(false);
    window.set_size_request(w, h);
    WidgetExt::realize(window);

    if let Some(xid) = xid_of(window) {
        if let Err(e) = x11::set_state(xid) {
            eprintln!("annwn: x11 state: {e}");
        }
        let place = move || {
            // GDK reports logical units; X11 wants physical pixels.
            let _ = x11::configure(
                xid,
                Some((x * scale, my * scale)),
                Some(((w * scale) as u32, (h * scale) as u32)),
            );
        };
        place();
        window.present();
        // Window managers may apply their own placement on map; reassert afterwards.
        glib::timeout_add_local_once(std::time::Duration::from_millis(50), place);
    } else {
        window.present();
    }
}

fn focus_terminal(window: &ApplicationWindow) {
    if let Some(nb) = window.child().and_then(|c| c.downcast::<Notebook>().ok()) {
        if let Some(page) = nb.current_page().and_then(|i| nb.nth_page(Some(i))) {
            page.grab_focus();
        }
    }
}
