use crate::drawing::Drawing;
use crate::font::{FontMetrics, Glyph};
use crate::prelude::*;
use ruffle_render::shape_utils::{DrawCommand, FillRule};

use crate::font::shaping::{OpenTypeFeatures, ShapedChar};
use crate::string::{WStr, WString};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use swf::FillStyle;

struct GlyphToDrawing<'a>(&'a mut Drawing);

/// Convert from a TTF outline, to a flash Drawing.
///
/// Note that the Y axis is flipped. I do not know why, but Flash does this.
impl ttf_parser::OutlineBuilder for GlyphToDrawing<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.draw_command(DrawCommand::MoveTo(Point::new(
            Twips::new(x as i32),
            Twips::new(-y as i32),
        )));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.draw_command(DrawCommand::LineTo(Point::new(
            Twips::new(x as i32),
            Twips::new(-y as i32),
        )));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.draw_command(DrawCommand::QuadraticCurveTo {
            control: Point::new(Twips::new(x1 as i32), Twips::new(-y1 as i32)),
            anchor: Point::new(Twips::new(x as i32), Twips::new(-y as i32)),
        });
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.draw_command(DrawCommand::CubicCurveTo {
            control_a: Point::new(Twips::new(x1 as i32), Twips::new(-y1 as i32)),
            control_b: Point::new(Twips::new(x2 as i32), Twips::new(-y2 as i32)),
            anchor: Point::new(Twips::new(x as i32), Twips::new(-y as i32)),
        });
    }

    fn close(&mut self) {
        self.0.close_path();
    }
}

pub struct FontFileData(Arc<dyn AsRef<[u8]>>);

impl FontFileData {
    pub fn new(data: impl AsRef<[u8]> + 'static) -> Self {
        Self(Arc::new(data))
    }

    pub fn new_shared(data: Arc<dyn AsRef<[u8]>>) -> Self {
        Self(data)
    }
}

impl std::ops::Deref for FontFileData {
    type Target = [u8];

    #[inline]
    fn deref(&self) -> &[u8] {
        self.0.as_ref().as_ref()
    }
}

impl std::fmt::Debug for FontFileData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("FontFileData").field(&"<data>").finish()
    }
}

/// Represents a raw font file (ie .ttf).
///
/// This should be shared and reused where possible, and it's reparsed every
/// time a new glyph is required.
///
/// Parsing of a font is near-free (according to [ttf_parser::Face::parse]),
/// but the storage isn't.
///
/// Font files may contain multiple individual font faces, but those font faces
/// may reuse the same Glyph from the same file. For this reason, glyphs are
/// reused where possible.
#[derive(Debug)]
pub struct FontFace {
    data: FontFileData,
    glyphs: Vec<OnceCell<Option<Glyph>>>,
    font_index: u32,

    ascender: i32,
    descender: i32,
    leading: i16,
    scale: f32,
    might_have_kerning: bool,

    /// Timffle: shaped FTE text (in font units, so independent of the size), so that
    /// rendering a laid-out line does not shape it again every frame.
    shaped: RefCell<ShapedCache>,
}

/// Timffle: shaped texts by features, then text (`None`: laid out per character).
/// Two levels so that a lookup borrows the text instead of copying it.
type ShapedCache = HashMap<OpenTypeFeatures, HashMap<WString, Option<Rc<[ShapedChar]>>>>;

/// Timffle: the shaping cache is cleared when it holds this many texts.
const SHAPED_CACHE_LIMIT: usize = 512;

impl FontFace {
    pub fn new(data: FontFileData, font_index: u32) -> Result<Self, ttf_parser::FaceParsingError> {
        // TODO: Support font collections

        // We validate that the font is good here, so we can just `.expect()` it later
        let face = ttf_parser::Face::parse(&data, font_index)?;

        let ascender = face.ascender() as i32;
        let descender = -face.descender() as i32;
        let leading = face.line_gap();
        let scale = face.units_per_em() as f32;
        let glyphs = vec![OnceCell::new(); face.number_of_glyphs() as usize];

        // [NA] TODO: This is technically correct for just Kerning, but in practice kerning comes in many forms.
        // We need to support GPOS to do better at this, but that's a bigger change to font rendering as a whole.
        let might_have_kerning = face
            .tables()
            .kern
            .map(|k| {
                k.subtables
                    .into_iter()
                    .any(|sub| sub.horizontal && !sub.has_state_machine)
            })
            .unwrap_or_default();

        Ok(Self {
            data,
            font_index,
            glyphs,
            ascender,
            descender,
            leading,
            scale,
            might_have_kerning,
            shaped: Default::default(),
        })
    }

    pub fn font_index(&self) -> u32 {
        self.font_index
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn metrics(&self) -> FontMetrics {
        FontMetrics {
            scale: self.scale,
            ascent: self.ascender,
            descent: self.descender,
            leading: self.leading,
            windows_face: None,
        }
    }

    pub fn get_glyph(&self, character: char) -> Option<&Glyph> {
        let face = ttf_parser::Face::parse(&self.data, self.font_index)
            .expect("Font was already checked to be valid");
        let glyph_id = face.glyph_index(character)?;
        self.glyph_by_id(Some(&face), glyph_id, character)
    }

    /// Timffle: the glyph with a glyph ID (shaped text draws ligature glyphs, which no
    /// character maps to); `character` is the first character it stands for.
    pub fn get_glyph_by_id(&self, glyph_id: u16, character: char) -> Option<&Glyph> {
        // Timffle: the face is only parsed for a glyph not built yet.
        self.glyph_by_id(None, ttf_parser::GlyphId(glyph_id), character)
    }

    fn glyph_by_id(
        &self,
        face: Option<&ttf_parser::Face<'_>>,
        glyph_id: ttf_parser::GlyphId,
        character: char,
    ) -> Option<&Glyph> {
        self.glyphs
            .get(glyph_id.0 as usize)?
            .get_or_init(|| {
                let parsed;
                let face = match face {
                    Some(face) => face,
                    None => {
                        parsed = ttf_parser::Face::parse(&self.data, self.font_index)
                            .expect("Font was already checked to be valid");
                        &parsed
                    }
                };
                let mut drawing = Drawing::new();
                // TTF uses NonZero
                drawing.new_fill(
                    Some(FillStyle::Color(Color::WHITE)),
                    Some(FillRule::NonZero),
                );
                if face
                    .outline_glyph(glyph_id, &mut GlyphToDrawing(&mut drawing))
                    .is_some()
                {
                    let advance = face.glyph_hor_advance(glyph_id).map_or_else(
                        || drawing.self_bounds(true).width(),
                        |a| Twips::new(a as i32),
                    );
                    Some(Glyph::from_drawing(character, advance, drawing))
                } else {
                    let advance = Twips::new(face.glyph_hor_advance(glyph_id)? as i32);
                    // If we have advance, then this is either an image, SVG or simply missing (ie whitespace)
                    Some(Glyph::whitespace(character, advance))
                }
            })
            .as_ref()
    }

    /// Timffle: `text` shaped with the font's OpenType tables (see `font::shaping`), or
    /// `None` when it has to be laid out character by character.
    pub fn shape(&self, text: &WStr, features: OpenTypeFeatures) -> Option<Rc<[ShapedChar]>> {
        if let Some(shaped) = self
            .shaped
            .borrow()
            .get(&features)
            .and_then(|texts| texts.get(text))
        {
            return shaped.clone();
        }
        let shaped =
            crate::font::shaping::shape(&self.data, self.font_index, text, features).map(Rc::from);
        let mut cache = self.shaped.borrow_mut();
        if cache.values().map(HashMap::len).sum::<usize>() >= SHAPED_CACHE_LIMIT {
            cache.clear();
        }
        cache
            .entry(features)
            .or_default()
            .insert(text.to_owned(), shaped.clone());
        shaped
    }

    pub fn has_kerning_info(&self) -> bool {
        self.might_have_kerning
    }

    pub fn get_kerning_offset(&self, left: char, right: char) -> Twips {
        let face = ttf_parser::Face::parse(&self.data, self.font_index)
            .expect("Font was already checked to be valid");

        if let Some(kern) = face.tables().kern
            && let (Some(left_glyph), Some(right_glyph)) =
                (face.glyph_index(left), face.glyph_index(right))
        {
            for subtable in kern.subtables {
                if subtable.horizontal
                    && let Some(value) = subtable.glyphs_kerning(left_glyph, right_glyph)
                {
                    return Twips::new(value as i32);
                }
            }
        }

        Twips::ZERO
    }
}
