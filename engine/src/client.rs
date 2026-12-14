//! One simulated client: Cinnabar's presentation runtime with our packs, a form and frames.
//! Input lives in `interact/input.rs`.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use client_ui::ui_runtime::presentation::UiPresentationRuntime;
use client_ui::ui_runtime::presentation::forms::{ServerUiPack, pack_harness, snapshot};
use client_ui::ui_runtime::{SequencedUiEvent, UiRuntime};
use image::RgbaImage;
use player_state::PlayerState;
use protocol::WorldEvent;
use serde_json::Value;
use ui::{DpiScale, UiNode, UiVisual};
use ui_engine::frame::EngineFrame;
use ui_engine::sources::RemoteImage;

use crate::fonts::{self, SmoothFont};
use crate::packs::{self, Pack};
use crate::screen::Screen;

/// Builds on the way to `Client::SETTLE_MS`.
const STEPS: u64 = 15;

pub struct Client {
    pub(crate) runtime: UiRuntime,
    pub(crate) presentation: UiPresentationRuntime,
    player: PlayerState,
    pixels: [u32; 2],
    form_id: u32,
    sequence: u64,
    empty: Option<RgbaImage>,
    /// The open form's images that are downloaded.
    urls: Vec<String>,
    server_pack: ServerUiPack,
}

/// A drawn label and where it is, in real px.
pub struct Label<'a> {
    pub node: &'a UiNode,
    pub text: String,
    pub min: [f32; 2],
    pub size: [f32; 2],
    /// Whether its middle is inside the list it scrolls in.
    pub shown: bool,
}

impl Client {
    /// Time a form gets to finish its entrance animations.
    pub const SETTLE_MS: u64 = 1500;

    pub fn new(packs: &[Pack], smooth: SmoothFont, screen: &Screen) -> Result<Self, String> {
        let mut presentation =
            pack_harness::engine_presentation().ok_or("the vanilla assets are missing; run setup again")?;
        let server_pack = packs::server_ui_pack(packs);
        presentation.set_server_ui_pack(&server_pack);
        presentation.set_gui_scale_preference(screen.gui_scale);
        presentation.set_touch_forms(screen.touch);
        let mut runtime = pack_harness::menu_runtime();
        runtime.set_session_glyphs(Some(fonts::glyphs(packs, smooth)));
        let (player, pixels) = (PlayerState::new(1), screen.pixels);
        Ok(Self {
            runtime,
            presentation,
            player,
            pixels,
            form_id: 100,
            sequence: 0,
            empty: None,
            urls: Vec::new(),
            server_pack,
        })
    }

    /// Opens a form on a fresh session, keeping the loaded packs.
    pub fn open(&mut self, form_json: &str) -> Result<(), String> {
        let glyphs = self.runtime.session_glyphs().clone();
        self.runtime = pack_harness::menu_runtime();
        self.runtime.set_session_glyphs(Some(glyphs));
        self.player = PlayerState::new(1);
        self.restart_animations();
        self.urls.clear();
        image_urls(&serde_json::from_str(form_json).map_err(|e| e.to_string())?, &mut self.urls);
        self.form_id += 1;
        self.sequence += 1;
        let packet = protocol::test_support::packets::modal_form_request_packet(self.form_id, form_json);
        let event = match protocol::into_world_event(packet, 0) {
            Ok(Some(WorldEvent::Ui(event))) => event,
            Ok(_) => return Err("the engine did not take this as a form".into()),
            Err(e) => return Err(format!("the engine rejected the form: {e:?}")),
        };
        let event = SequencedUiEvent {
            session_id: self.runtime.session_id(),
            fifo_sequence: self.sequence,
            local_millis: 0,
            server_tick: None,
            event,
        };
        self.runtime.apply(&mut self.player, event).map(drop).map_err(|e| format!("open form: {e:?}"))
    }

    /// One frame at `now_ms`, rasterized on the CPU.
    pub fn frame(&mut self, now_ms: u64) -> Result<RgbaImage, String> {
        let input = self
            .presentation
            .build(&self.player, &self.runtime, now_ms, self.pixels, dpi())
            .map_err(|e| format!("build frame: {e:?}"))?;
        Ok(snapshot::rasterize(&input))
    }

    /// Builds the frame at `now_ms` without drawing it.
    pub fn build(&mut self, now_ms: u64) -> Result<(), String> {
        let built = self.presentation.build(&self.player, &self.runtime, now_ms, self.pixels, dpi());
        built.map(drop).map_err(|e| format!("build frame: {e:?}"))
    }

    /// The screen without a form.
    pub fn empty(&mut self) -> Result<RgbaImage, String> {
        if let Some(image) = &self.empty {
            return Ok(image.clone());
        }
        let runtime = std::mem::replace(&mut self.runtime, pack_harness::menu_runtime());
        let image = self.frame(0);
        self.runtime = runtime;
        Ok(self.empty.insert(image?).clone())
    }

    /// Loads the packs anew. The engine keeps a limited number of textures, so without this a form's
    /// picture depends on the forms drawn before it.
    pub fn reload_packs(&mut self) {
        self.presentation.set_server_ui_pack(&self.server_pack);
    }

    /// Without this a form goes on with the animations of the one before it.
    fn restart_animations(&mut self) {
        if let Some(mut animator) = self.presentation.form_animator() {
            *animator = json_ui::Animator::new();
        }
    }

    /// The open form's images in the download state `wanted`.
    fn downloads(&self, wanted: RemoteImage) -> Vec<&str> {
        let Some(engine) = self.presentation.form_engine() else { return Vec::new() };
        let state = |url: &str| engine.textures.remote.state(url);
        self.urls.iter().map(String::as_str).filter(|url| state(url) == wanted).collect()
    }

    /// The open form's images that could not be downloaded.
    pub fn failed_downloads(&self) -> Vec<&str> {
        self.downloads(RemoteImage::Failed)
    }

    fn textures_settled(&self) -> bool {
        self.downloads(RemoteImage::Loading).is_empty() && self.presentation.textures_settled()
    }

    /// The open form at `SETTLE_MS`, with its textures loaded and its entrance played.
    pub fn settled(&mut self) -> Result<RgbaImage, String> {
        self.warm()?;
        for step in 0..STEPS {
            self.build(step * Self::SETTLE_MS / STEPS)?;
        }
        self.frame(Self::SETTLE_MS)
    }

    /// Builds the open form until every texture it shows up to `SETTLE_MS` has loaded, then puts its
    /// animations back to the start.
    pub fn warm(&mut self) -> Result<(), String> {
        // A build asks for one or two textures, other threads read and decode them in turns, and later
        // builds pick them up. The engine repeats a build whose time did not change, so the clock moves.
        let deadline = Instant::now() + Duration::from_secs(30);
        let (mut before, mut quiet_passes) = (None, 0);
        while quiet_passes < 2 && Instant::now() < deadline {
            let mut quiet = true;
            for step in 0..=STEPS {
                self.build(step * Self::SETTLE_MS / STEPS)?;
                while !self.textures_settled() && Instant::now() < deadline {
                    quiet = false;
                    std::thread::sleep(Duration::from_millis(1));
                    self.build(step * Self::SETTLE_MS / STEPS)?;
                }
            }
            let after = self.presentation.form_engine().map(|engine| engine.texture_stamp());
            quiet_passes = if quiet && after == before { quiet_passes + 1 } else { 0 };
            before = after;
        }
        self.restart_animations();
        Ok(())
    }

    /// Every label of the last frame, scrolled out of view or not.
    pub fn labels(&self) -> Vec<Label<'_>> {
        let nodes = pack_harness::menu_nodes(&self.presentation);
        let by_id: BTreeMap<_, _> = nodes.iter().map(|node| (node.id(), node)).collect();
        let corners = |node: &UiNode| {
            let (min, max) = (node.bounds().min(), node.bounds().max());
            ([min.x(), min.y()], [max.x() - min.x(), max.y() - min.y()])
        };
        let label = |node| {
            let UiVisual::Text { layout, .. } = UiNode::visual(node) else { return None };
            let (mut min, size) = corners(node);
            let mut shown = true;
            // Bounds count from the parent's corner, and a clipping parent hides what leaves it.
            let mut parent = node.parent().and_then(|id| by_id.get(&id));
            while let Some(node) = parent {
                let (corner, room) = corners(node);
                let inside = |i: usize| (0.0..room[i]).contains(&(min[i] + size[i] / 2.0));
                shown &= !node.clips_children() || (inside(0) && inside(1));
                min = [min[0] + corner[0], min[1] + corner[1]];
                parent = node.parent().and_then(|id| by_id.get(&id));
            }
            let text = layout.glyphs().iter().map(|glyph| glyph.codepoint).collect();
            Some(Label { node, text, min, size, shown })
        };
        nodes.iter().filter_map(label).collect()
    }

    /// The open form's last layout: where everything is and what can be hit.
    pub fn layout(&self) -> Option<EngineFrame> {
        let identity = self.runtime.server_forms().active()?.identity;
        self.presentation.form_engine_frame(identity).cloned()
    }

    /// The screen in GUI px, and real px per GUI px.
    pub fn gui(&self) -> Option<([f64; 2], f32)> {
        let frame = self.layout()?;
        let side = |i: usize| f64::from((self.pixels[i] as f32 - 2.0 * frame.origin[i]) / frame.scale);
        Some(([side(0), side(1)], frame.scale))
    }
}

/// Collects the `data` of every `{"type": "url", "data": "https://..."}`.
fn image_urls(json: &Value, urls: &mut Vec<String>) {
    match json {
        Value::Array(items) => items.iter().for_each(|item| image_urls(item, urls)),
        Value::Object(fields) => {
            if let ("url", Some(url)) = (json["type"].as_str().unwrap_or_default(), json["data"].as_str()) {
                urls.push(url.to_owned());
            }
            fields.values().for_each(|value| image_urls(value, urls));
        }
        _ => {}
    }
}

fn dpi() -> DpiScale {
    DpiScale::new(1.0).expect("1.0 is a valid scale")
}
