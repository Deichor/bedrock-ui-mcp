//! Screen sizes: a preset name, `WIDTHxHEIGHT` or `WIDTHxHEIGHT@GUI_SCALE`.

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub name: String,
    pub pixels: [u32; 2],
    /// None: Cinnabar's automatic desktop rule. A scale above the automatic one is lowered to it.
    pub gui_scale: Option<u8>,
    /// Forms build the parts packs keep for touch screens.
    pub touch: bool,
}

const TOUCH: &[&str] = &["android", "iphone"];
const PRESETS: &[(&str, [u32; 2], Option<u8>)] = &[
    ("pc-1080p", [1920, 1080], None),
    ("pc-1440p", [2560, 1440], None),
    ("pc-4k", [3840, 2160], Some(8)),
    ("android", [2400, 1080], None),
    ("iphone", [2532, 1170], None),
];

const MAX_SIDE: u32 = 8192;

impl Screen {
    pub fn parse(text: &str) -> Result<Self, String> {
        if let Some((name, pixels, gui_scale)) = PRESETS.iter().find(|p| p.0 == text) {
            return Ok(Self {
                name: (*name).into(),
                pixels: *pixels,
                gui_scale: *gui_scale,
                touch: TOUCH.contains(name),
            });
        }
        let bad = || {
            let names: Vec<_> = PRESETS.iter().map(|p| p.0).collect();
            format!("size {text:?}: use {}, WIDTHxHEIGHT or WIDTHxHEIGHT@SCALE", names.join(", "))
        };
        let (dims, scale) = match text.split_once('@') {
            Some((dims, scale)) => {
                (dims, Some(scale.parse::<u8>().ok().filter(|s| (1..=8).contains(s)).ok_or_else(bad)?))
            }
            None => (text, None),
        };
        let (w, h) = dims.split_once('x').ok_or_else(bad)?;
        let side = |v: &str| v.parse::<u32>().ok().filter(|v| (1..=MAX_SIDE).contains(v)).ok_or_else(bad);
        Ok(Self { name: text.replace('@', "-s"), pixels: [side(w)?, side(h)?], gui_scale: scale, touch: false })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(Screen::parse("pc-4k").unwrap().pixels, [3840, 2160]);
        let custom = Screen::parse("1280x720@2").unwrap();
        assert_eq!((custom.pixels, custom.gui_scale), ([1280, 720], Some(2)));
        assert_eq!(custom.name, "1280x720-s2");
        for bad in ["tv", "0x10", "10x", "99999x10", "10x10@9"] {
            assert!(Screen::parse(bad).is_err(), "{bad}");
        }
    }
}
