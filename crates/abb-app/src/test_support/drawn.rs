use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};

use gpui::{
    Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, Hsla, LineLayout, Pixels,
    PlatformTextSystem, RenderGlyphParams, Result, Size, TextRenderingMode,
};

use super::{Node, Tree};

thread_local! {
    static DRAWN: std::cell::RefCell<Option<Arc<Drawn>>> = const { std::cell::RefCell::new(None) };
}

type Drawn = Mutex<BTreeSet<String>>;

struct RecordingText {
    inner: Arc<dyn PlatformTextSystem>,
    drawn: Arc<Drawn>,
}

pub fn recording(inner: Arc<dyn PlatformTextSystem>) -> Arc<dyn PlatformTextSystem> {
    let drawn = Arc::new(Drawn::default());
    DRAWN.set(Some(Arc::clone(&drawn)));
    Arc::new(RecordingText { inner, drawn })
}

impl PlatformTextSystem for RecordingText {
    fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> Result<()> {
        if fonts.is_empty() {
            return Ok(());
        }
        self.inner.add_fonts(fonts)
    }

    fn all_font_names(&self) -> Vec<String> {
        self.inner.all_font_names()
    }

    fn font_id(&self, descriptor: &Font) -> Result<FontId> {
        self.inner.font_id(descriptor)
    }

    fn prewarm_fonts(&self, font_ids: &[FontId]) {
        self.inner.prewarm_fonts(font_ids);
    }

    fn font_metrics(&self, font_id: FontId) -> FontMetrics {
        self.inner.font_metrics(font_id)
    }

    fn typographic_bounds(&self, font_id: FontId, glyph_id: GlyphId) -> Result<Bounds<f32>> {
        self.inner.typographic_bounds(font_id, glyph_id)
    }

    fn advance(&self, font_id: FontId, glyph_id: GlyphId) -> Result<Size<f32>> {
        self.inner.advance(font_id, glyph_id)
    }

    fn glyph_for_char(&self, font_id: FontId, ch: char) -> Option<GlyphId> {
        self.inner.glyph_for_char(font_id, ch)
    }

    fn glyph_raster_bounds(&self, params: &RenderGlyphParams) -> Result<Bounds<DevicePixels>> {
        self.inner.glyph_raster_bounds(params)
    }

    fn rasterize_glyph(
        &self,
        params: &RenderGlyphParams,
        raster_bounds: Bounds<DevicePixels>,
    ) -> Result<(Size<DevicePixels>, Vec<u8>)> {
        self.inner.rasterize_glyph(params, raster_bounds)
    }

    fn layout_line(&self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
        self.drawn
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(text.to_string());
        self.inner.layout_line(text, font_size, runs)
    }

    fn recommended_rendering_mode(&self, font_id: FontId, font_size: Pixels) -> TextRenderingMode {
        self.inner.recommended_rendering_mode(font_id, font_size)
    }

    fn glyph_dilation_for_color(&self, color: Hsla) -> u8 {
        self.inner.glyph_dilation_for_color(color)
    }
}

pub fn silent_text(cx: &mut gpui::VisualTestContext) -> Vec<String> {
    let Some(drawn) = DRAWN.with_borrow(Clone::clone) else {
        return Vec::new();
    };
    cx.simulate_accessibility_activation();
    cx.update(|window, cx| {
        cx.text_system()
            .add_fonts(Vec::new())
            .expect("text is laid out again");
        drawn.lock().unwrap_or_else(PoisonError::into_inner).clear();
        window.draw(cx).clear(cx);
    });
    let tree = Tree::last_drawn(cx);
    let drawn = drawn.lock().unwrap_or_else(PoisonError::into_inner);
    unsaid(&tree, &drawn)
}

fn unsaid(tree: &Tree, drawn: &BTreeSet<String>) -> Vec<String> {
    let readable: Vec<String> = tree.nodes.iter().map(Node::readable).collect();
    drawn
        .iter()
        .filter(|line| {
            let words = spoken(line);
            words.chars().count() > 1 && !readable.iter().any(|text| text.contains(&words))
        })
        .cloned()
        .collect()
}

fn spoken(text: &str) -> String {
    let words = text.split(|ch: char| !ch.is_alphanumeric());
    words.collect::<String>().to_lowercase()
}

impl Node {
    fn readable(&self) -> String {
        [
            &self.name,
            &self.value,
            &self.placeholder,
            &self.description,
        ]
        .map(|text| spoken(text))
        .concat()
    }
}
