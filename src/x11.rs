use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ConfigureWindowAux, ConnectionExt, PropMode,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// Marks the window above others, sticky, and hidden from taskbar/pager.
/// Set as an initial property so it applies the next time the window is mapped.
pub fn set_state(xid: u32) -> Result<(), Box<dyn std::error::Error>> {
    let (conn, _) = RustConnection::connect(None)?;
    let atom = |n: &str| -> Result<u32, Box<dyn std::error::Error>> {
        Ok(conn.intern_atom(false, n.as_bytes())?.reply()?.atom)
    };
    let state = atom("_NET_WM_STATE")?;
    let atoms = [
        atom("_NET_WM_STATE_ABOVE")?,
        atom("_NET_WM_STATE_STICKY")?,
        atom("_NET_WM_STATE_SKIP_TASKBAR")?,
        atom("_NET_WM_STATE_SKIP_PAGER")?,
    ];
    conn.change_property32(PropMode::REPLACE, xid, state, AtomEnum::ATOM, &atoms)?;
    conn.flush()?;
    Ok(())
}

/// Removes the always-on-top/sticky/skip-taskbar hints (used for the standalone window mode).
pub fn clear_state(xid: u32) -> Result<(), Box<dyn std::error::Error>> {
    let (conn, _) = RustConnection::connect(None)?;
    let state = conn.intern_atom(false, b"_NET_WM_STATE")?.reply()?.atom;
    conn.delete_property(xid, state)?;
    conn.flush()?;
    Ok(())
}

/// Moves and/or resizes the window in physical pixels; `None` leaves that value unchanged.
pub fn configure(
    xid: u32,
    pos: Option<(i32, i32)>,
    size: Option<(u32, u32)>,
) -> Result<(), Box<dyn std::error::Error>> {
    let (conn, _) = RustConnection::connect(None)?;
    let mut aux = ConfigureWindowAux::new();
    if let Some((x, y)) = pos {
        aux = aux.x(x).y(y);
    }
    if let Some((w, h)) = size {
        aux = aux.width(w).height(h);
    }
    conn.configure_window(xid, &aux)?;
    conn.flush()?;
    Ok(())
}

/// Pointer position in root (physical pixel) coordinates.
pub fn pointer() -> Option<(i32, i32)> {
    let (conn, screen) = RustConnection::connect(None).ok()?;
    let root = conn.setup().roots[screen].root;
    let r = conn.query_pointer(root).ok()?.reply().ok()?;
    Some((r.root_x as i32, r.root_y as i32))
}
