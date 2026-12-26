use resvg::tiny_skia;
use resvg::usvg;
use tray_icon::Icon;

use crate::config::{CURSOR_SVG, TRAY_ICON_SIZE};

pub fn render_svg(size: u32) -> Result<tiny_skia::Pixmap, Box<dyn std::error::Error>> {
    let tree = usvg::Tree::from_str(
        CURSOR_SVG,
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    )?;
    let svg_size = tree.size();
    let scale = size as f32 / svg_size.width().max(svg_size.height());
    let mut pixmap = tiny_skia::Pixmap::new(size, size).ok_or("failed to allocate pixmap")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Ok(pixmap)
}

pub fn load_tray_icon() -> Result<Icon, Box<dyn std::error::Error>> {
    let pixmap = render_svg(TRAY_ICON_SIZE)?;
    let mut rgba = pixmap.data().to_vec();
    for pixel in rgba.chunks_exact_mut(4) {
        let alpha = pixel[3] as u32;
        if alpha > 0 && alpha < 255 {
            pixel[0] = ((pixel[0] as u32 * 255) / alpha).min(255) as u8;
            pixel[1] = ((pixel[1] as u32 * 255) / alpha).min(255) as u8;
            pixel[2] = ((pixel[2] as u32 * 255) / alpha).min(255) as u8;
        }
    }
    Ok(Icon::from_rgba(rgba, TRAY_ICON_SIZE, TRAY_ICON_SIZE)?)
}
