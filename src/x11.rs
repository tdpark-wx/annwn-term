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

/// Moves and resizes the window in physical pixels.
pub fn place(xid: u32, x: i32, y: i32, w: u32, h: u32) -> Result<(), Box<dyn std::error::Error>> {
    let (conn, _) = RustConnection::connect(None)?;
    conn.configure_window(
        xid,
        &ConfigureWindowAux::new().x(x).y(y).width(w).height(h),
    )?;
    conn.flush()?;
    Ok(())
}
