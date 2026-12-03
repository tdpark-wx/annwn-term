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
}

type WindowSlot = Rc<RefCell<Option<ApplicationWindow>>>;

fn main() -> glib::ExitCode {
    // GNOME's Wayland compositor has no layer-shell; XWayland lets us position the window.
    // SAFETY: called before any other threads are started.
    unsafe { std::env::set_var("GDK_BACKEND", "x11") };

    let app = Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| install_css());
    let slot: WindowSlot = Rc::new(RefCell::new(None));

    let toggle = gio::SimpleAction::new("toggle", None);
    let show = gio::SimpleAction::new("show", None);
    let hide = gio::SimpleAction::new("hide", None);
    let next_monitor = gio::SimpleAction::new("next-monitor", None);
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
        next_monitor.connect_activate(move |_, _| {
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
        "window.annwn, window.annwn * { background: transparent; box-shadow: none; border: none; outline: none; }",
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

fn build_window(app: &Application) -> ApplicationWindow {
    let notebook = Notebook::new();
    notebook.set_scrollable(true);
    notebook.set_show_tabs(false);

    let window = ApplicationWindow::builder()
        .application(app)
        .title("annwn")
        .decorated(false)
        .child(&notebook)
        .build();
    window.set_hide_on_close(true);
    window.add_css_class("annwn");

    {
        // Tab bar is only useful with more than one tab.
        let update = |nb: &Notebook, _: &gtk4::Widget, _: u32| nb.set_show_tabs(nb.n_pages() > 1);
        notebook.connect_page_added(update);
        notebook.connect_page_removed(update);
    }

    // Keep keyboard focus on the visible terminal after any tab change.
    notebook.connect_switch_page(|_, page, _| {
        let page = page.clone();
        glib::idle_add_local_once(move || {
            page.grab_focus();
        });
    });

    let controller = gtk4::ShortcutController::new();
    controller.set_scope(gtk4::ShortcutScope::Local);
    controller.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let add = |trigger: &str, f: Box<dyn Fn(&Notebook, &ApplicationWindow) + 'static>| {
        let (nb, win) = (notebook.clone(), window.clone());
        let action = gtk4::CallbackAction::new(move |_, _| {
            f(&nb, &win);
            glib::Propagation::Stop
        });
        controller.add_shortcut(gtk4::Shortcut::new(
            gtk4::ShortcutTrigger::parse_string(trigger),
            Some(action),
        ));
    };
    add("<Control><Shift>t", Box::new(|nb, win| new_tab(nb, win)));
    add(
        "<Control>Page_Down",
        Box::new(|nb, _| {
            let n = nb.n_pages();
            if n > 0 {
                nb.set_current_page(Some((nb.current_page().unwrap_or(0) + 1) % n));
            }
        }),
    );
    add(
        "<Control>Page_Up",
        Box::new(|nb, _| {
            let n = nb.n_pages();
            if n > 0 {
                nb.set_current_page(Some((nb.current_page().unwrap_or(0) + n - 1) % n));
            }
        }),
    );
    window.add_controller(controller);

    new_tab(&notebook, &window);
    window
}

fn new_tab(notebook: &Notebook, window: &ApplicationWindow) {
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
    label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    label.set_max_width_chars(24);
    let page = notebook.append_page(&term, Some(&label));
    notebook.set_tab_reorderable(&term, true);
    notebook.set_current_page(Some(page));

    spawn_shell(&term, &cfg);
    {
        let (notebook, window) = (notebook.clone(), window.clone());
        term.connect_child_exited(move |t, _| {
            if let Some(i) = notebook.page_num(t) {
                notebook.remove_page(Some(i));
            }
            if notebook.n_pages() == 0 {
                window.set_visible(false);
                new_tab(&notebook, &window);
            }
        });
    }
    term.connect_window_title_changed(move |t| {
        let title = t.window_title().map(|s| s.to_string()).unwrap_or_default();
        label.set_text(if title.is_empty() { "shell" } else { &title });
    });
}

fn spawn_shell(term: &Terminal, cfg: &Config) {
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
        |res| {
            if let Err(e) = res {
                eprintln!("annwn: failed to spawn shell: {e}");
            }
        },
    );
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
    // Re-read geometry settings on every show so config edits apply without restart.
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
    let w = (mw * cfg.width_percent as i32 / 100).max(100);
    let h = (mh * cfg.height_percent as i32 / 100).max(50);
    let x = mx + (mw - w) / 2;

    window.set_default_size(w, h);
    window.set_resizable(false);
    window.set_size_request(w, h);
    WidgetExt::realize(window);

    let xid = window
        .surface()
        .and_then(|s| s.downcast::<X11Surface>().ok())
        .map(|s| s.xid() as u32);
    if let Some(xid) = xid {
        if let Err(e) = x11::set_state(xid) {
            eprintln!("annwn: x11 state: {e}");
        }
        let place = move || {
            // GDK reports logical units; X11 wants physical pixels.
            let _ = x11::place(
                xid,
                x * scale,
                my * scale,
                (w * scale) as u32,
                (h * scale) as u32,
            );
        };
        place();
        window.present();
        focus_terminal(window);
        // Window managers may apply their own placement on map; reassert afterwards.
        glib::timeout_add_local_once(std::time::Duration::from_millis(50), place);
    } else {
        window.present();
        focus_terminal(window);
    }
}

fn focus_terminal(window: &ApplicationWindow) {
    if let Some(nb) = window.child().and_then(|c| c.downcast::<Notebook>().ok()) {
        if let Some(page) = nb.current_page().and_then(|i| nb.nth_page(Some(i))) {
            page.grab_focus();
        }
    }
}
