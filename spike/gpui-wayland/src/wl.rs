//! Raw Wayland helpers the spike validates outside GPUI:
//! - `org_kde_kwin_fake_input` key injection (replaces xdotool),
//! - `ext_data_control_v1` multi-MIME clipboard source (replaces the X11 selection owner).
//!
//! Each helper opens its own Wayland connection, so it never touches GPUI's event loop.

use std::{io::Write, time::Duration};

use anyhow::{Context as _, Result, anyhow};
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_registry, wl_seat::WlSeat},
};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1::{self, ExtDataControlDeviceV1},
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_offer_v1::ExtDataControlOfferV1,
    ext_data_control_source_v1::{self, ExtDataControlSourceV1},
};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;

// ---------------------------------------------------------------------------
// fake_input
// ---------------------------------------------------------------------------

pub const KEY_ENTER: u32 = 28;
pub const KEY_LEFTCTRL: u32 = 29;
pub const KEY_V: u32 = 47;

struct FakeState;

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for FakeState {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_noop!(FakeState: ignore OrgKdeKwinFakeInput);

/// A connected, authenticated fake-input handle.
pub struct FakeInput {
    conn: Connection,
    queue: wayland_client::EventQueue<FakeState>,
    fake: OrgKdeKwinFakeInput,
}

impl FakeInput {
    pub fn connect() -> Result<Self> {
        let conn = Connection::connect_to_env().context("connect wayland")?;
        let (globals, mut queue) = registry_queue_init::<FakeState>(&conn)?;
        let qh = queue.handle();
        let fake: OrgKdeKwinFakeInput = globals
            .bind(&qh, 4..=5, ())
            .map_err(|e| anyhow!("org_kde_kwin_fake_input v4+ unavailable: {e}"))?;
        fake.authenticate("searchis-spike".into(), "Searchis auto-paste spike".into());
        queue.roundtrip(&mut FakeState)?;
        let mut this = Self { conn, queue, fake };
        if std::env::var_os("SPIKE_NO_WARMUP").is_none() {
            // KWin drops the first event of a fresh fake-input device. Warm it up
            // with a zero pointer motion: NOT a key, because a lone Shift/Ctrl tap
            // toggles Rime/fcitx5 Chinese/English mode for the focused app.
            this.fake.pointer_motion(0.0, 0.0);
            this.queue.roundtrip(&mut FakeState)?;
            std::thread::sleep(Duration::from_millis(30));
        }
        Ok(this)
    }

    fn key(&mut self, code: u32, pressed: bool) -> Result<()> {
        self.fake.keyboard_key(code, if pressed { 1 } else { 0 });
        self.queue.roundtrip(&mut FakeState)?;
        Ok(())
    }

    pub fn tap(&mut self, code: u32) -> Result<()> {
        self.key(code, true)?;
        self.key(code, false)
    }

    pub fn chord(&mut self, modifier: u32, code: u32) -> Result<()> {
        self.key(modifier, true)?;
        self.tap(code)?;
        self.key(modifier, false)
    }

    /// Types lowercase ASCII letters, digits and spaces.
    pub fn type_ascii(&mut self, text: &str) -> Result<()> {
        for ch in text.chars() {
            let code = ascii_keycode(ch).ok_or_else(|| anyhow!("unsupported char {ch:?}"))?;
            self.tap(code)?;
            std::thread::sleep(Duration::from_millis(15));
        }
        Ok(())
    }

    pub fn flush(&self) -> Result<()> {
        self.conn.flush()?;
        Ok(())
    }
}

fn ascii_keycode(ch: char) -> Option<u32> {
    const LETTERS: [u32; 26] = [
        30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47,
        17, 45, 21, 44,
    ];
    match ch {
        'a'..='z' => Some(LETTERS[(ch as u8 - b'a') as usize]),
        '1'..='9' => Some(2 + (ch as u32 - '1' as u32)),
        '0' => Some(11),
        ' ' => Some(57),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// ext_data_control clipboard source
// ---------------------------------------------------------------------------

struct ClipState {
    entries: Vec<(String, Vec<u8>)>,
    cancelled: bool,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for ClipState {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_noop!(ClipState: ignore WlSeat);
delegate_noop!(ClipState: ignore ExtDataControlManagerV1);
delegate_noop!(ClipState: ignore ExtDataControlOfferV1);

impl Dispatch<ExtDataControlDeviceV1, ()> for ClipState {
    fn event(
        _: &mut Self,
        _: &ExtDataControlDeviceV1,
        _: ext_data_control_device_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }

    event_created_child!(ClipState, ExtDataControlDeviceV1, [
        ext_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ExtDataControlOfferV1, ()),
    ]);
}

impl Dispatch<ExtDataControlSourceV1, ()> for ClipState {
    fn event(
        state: &mut Self,
        source: &ExtDataControlSourceV1,
        event: ext_data_control_source_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_data_control_source_v1::Event::Send { mime_type, fd } => {
                let payload = state
                    .entries
                    .iter()
                    .find(|(mime, _)| *mime == mime_type)
                    .map(|(_, bytes)| bytes.clone());
                if let Some(bytes) = payload {
                    let mut file = std::fs::File::from(fd);
                    let _ = file.write_all(&bytes);
                }
                eprintln!("CLIP_SEND mime={mime_type}");
            }
            ext_data_control_source_v1::Event::Cancelled => {
                state.cancelled = true;
                source.destroy();
                eprintln!("CLIP_CANCELLED");
            }
            _ => {}
        }
    }
}

/// Owns the clipboard with several MIME types on a background thread until
/// another client replaces the selection. Returns once the selection is set.
pub fn set_clipboard(entries: Vec<(String, Vec<u8>)>) -> Result<()> {
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<()>>();
    std::thread::Builder::new()
        .name("data-control-source".into())
        .spawn(move || {
            let run = || -> Result<()> {
                let conn = Connection::connect_to_env()?;
                let (globals, mut queue) = registry_queue_init::<ClipState>(&conn)?;
                let qh = queue.handle();
                let manager: ExtDataControlManagerV1 = globals
                    .bind(&qh, 1..=1, ())
                    .map_err(|e| anyhow!("ext_data_control_manager_v1 unavailable: {e}"))?;
                let seat: WlSeat = globals.bind(&qh, 1..=9, ())?;
                let device = manager.get_data_device(&seat, &qh, ());
                let source = manager.create_data_source(&qh, ());
                for (mime, _) in &entries {
                    source.offer(mime.clone());
                }
                device.set_selection(Some(&source));
                let mut state = ClipState { entries, cancelled: false };
                queue.roundtrip(&mut state)?;
                let _ = ready_tx.send(Ok(()));
                while !state.cancelled {
                    queue.blocking_dispatch(&mut state)?;
                }
                drop(device);
                Ok(())
            };
            if let Err(err) = run() {
                eprintln!("CLIP_ERROR {err:#}");
            }
        })?;
    ready_rx
        .recv_timeout(Duration::from_secs(3))
        .map_err(|_| anyhow!("clipboard thread did not become ready"))?
}
