//! A line of text drawn in a picture, without a window: by Pango, with the desktop's fonts (another one
//! for the letters the one asked for doesn't have).

use pangocairo::cairo::{Context, Format, ImageSurface};
use pangocairo::pango;

/// A font by its name and the height of its letters, in pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub family: String,
    pub height: i32,
}

fn layout(context: &Context, font: &Font, text: &str) -> pango::Layout {
    let mut description = pango::FontDescription::new();
    description.set_family(&font.family);
    description.set_absolute_size(f64::from(font.height * pango::SCALE));
    let layout = pangocairo::functions::create_layout(context);
    layout.set_font_description(Some(&description));
    layout.set_single_paragraph_mode(true);
    layout.set_text(text);
    layout
}

/// The width and height of the text.
pub fn size(font: &Font, text: &str) -> Result<(i32, i32), String> {
    let surface = ImageSurface::create(Format::A8, 1, 1).map_err(|e| e.to_string())?;
    let context = Context::new(&surface).map_err(|e| e.to_string())?;
    Ok(layout(&context, font, text).pixel_size())
}

/// How much of each pixel the text covers (0 to 255), row by row in a picture of this size, from its
/// top left corner.
pub fn cover(font: &Font, text: &str, width: i32, height: i32) -> Result<Vec<u8>, String> {
    let mut surface = ImageSurface::create(Format::A8, width, height).map_err(|e| e.to_string())?;
    {
        let context = Context::new(&surface).map_err(|e| e.to_string())?;
        pangocairo::functions::show_layout(&context, &layout(&context, font, text));
    }
    let stride = surface.stride() as usize;
    let data = surface.data().map_err(|e| e.to_string())?;
    Ok(data.chunks(stride.max(1)).take(height as usize).flat_map(|row| &row[..width as usize]).copied().collect())
}
