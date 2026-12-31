use okami_core::{atomic::write_atomic_str, lua_config::config_dir};
use std::cell::Cell;
pub const FONTS: [&str; 4] = [
    "JetBrainsMono Nerd Font",
    "DejaVu Sans",
    "DejaVu Serif",
    "Liberation Mono",
];
pub const COLORS: [Option<u32>; 4] = [None, Some(0xffffff), Some(0x131313), Some(0xffeac0)];
#[derive(Clone, Copy, Default)]
pub struct Typography {
    pub font: usize,
    pub color: usize,
    pub size: usize,
}
thread_local! {static PREF: Cell<Typography> = Cell::new(Typography::load());}
impl Typography {
    fn load() -> Self {
        let data = std::fs::read_to_string(config_dir().join("typeface")).unwrap_or_default();
        let mut values = data
            .split_whitespace()
            .map(|s| s.parse::<usize>().unwrap_or_default().min(3));
        Self {
            font: values.next().unwrap_or_default(),
            color: values.next().unwrap_or_default(),
            size: values.next().unwrap_or_default(),
        }
    }
    pub fn current() -> Self {
        PREF.with(Cell::get)
    }
    pub fn save(self) -> std::io::Result<()> {
        write_atomic_str(
            &config_dir().join("typeface"),
            &format!("{} {} {}", self.font, self.color, self.size),
        )?;
        PREF.with(|p| p.set(self));
        Ok(())
    }
}
pub fn text_px(px: f32) -> gpui::Pixels {
    gpui::px(px * [1., 1.10, 1.20, 1.30][Typography::current().size])
}
