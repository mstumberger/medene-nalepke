//! Sličice dizajnov: vsaka vsebina se izriše enkrat, najdlje neuporabljene se zavržejo.
use crate::model::Fields;
use crate::output;
use crate::render::Rendered;
use crate::template::Template;
use eframe::egui;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

const CAPACITY: usize = 64;
/// Daljša stranica sličice v pikah.
const THUMB_PX: f64 = 360.0;

pub struct Thumbs {
    /// ključ -> (tekstura, zadnja uporaba, prehod izrisa okna ob njej)
    map: HashMap<String, (egui::TextureHandle, u64, u64)>,
    tick: u64,
    capacity: usize,
    px: f64,
}

impl Default for Thumbs {
    fn default() -> Self {
        Thumbs::new()
    }
}

impl Thumbs {
    pub fn new() -> Thumbs {
        Thumbs::with_size(CAPACITY, THUMB_PX)
    }

    /// Običajno največ `capacity` tekstur z daljšo stranico `px` pik.
    pub fn with_size(capacity: usize, px: f64) -> Thumbs {
        Thumbs { map: HashMap::new(), tick: 0, capacity: capacity.max(1), px }
    }

    /// Ključ vsebine: enak, dokler se ne spremeni dizajn ali vsebina.
    pub fn key(t: &Template, fields: &Fields) -> String {
        let mut h = DefaultHasher::new();
        t.to_toml().hash(&mut h);
        format!("{fields:?}").hash(&mut h);
        format!("{:016x}", h.finish())
    }

    /// Tekstura za ključ; `render` se pokliče le, če je še ni. Sličica je obrezana po liniji reza.
    /// Če izris ne uspe, je sličica prazna.
    pub fn get(&mut self, ctx: &egui::Context, key: &str, render: impl FnOnce() -> Rendered) -> egui::TextureHandle {
        self.tick += 1;
        let pass = ctx.cumulative_pass_nr();
        if let Some((texture, used, seen)) = self.map.get_mut(key) {
            (*used, *seen) = (self.tick, pass);
            return texture.clone();
        }
        let r = render();
        let per_mm = self.px / r.w.max(r.h).max(1.0);
        let image = match output::rasterize(&r.preview_svg(true), per_mm, false) {
            Ok(pm) => egui::ColorImage::from_rgba_premultiplied([pm.width() as usize, pm.height() as usize], pm.data()),
            Err(_) => egui::ColorImage::new([1, 1], egui::Color32::TRANSPARENT),
        };
        let texture = ctx.load_texture(format!("slicica-{key}"), image, egui::TextureOptions::LINEAR);
        // Kar je na zaslonu zdaj ali je bilo v prejšnjem prehodu, ostane: seznam, daljši od zaloge,
        // bi sicer vsakič znova izrisal vse sličice.
        while self.map.len() >= self.capacity {
            let old = self.map.iter().filter(|(_, (.., seen))| seen + 1 < pass);
            let Some(oldest) = old.min_by_key(|(_, (_, used, _))| *used).map(|(k, _)| k.clone()) else { break };
            self.map.remove(&oldest);
        }
        self.map.insert(key.to_string(), (texture.clone(), self.tick, pass));
        texture
    }
}
