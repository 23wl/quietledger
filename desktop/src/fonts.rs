//! Fonts for the UI.
//!
//! The UI uses a system font when one is found (so text renders on Linux,
//! Windows and Mac), with the bundled DejaVu Sans as a fallback. The PDF
//! export always embeds the bundled font, so exported files look the same
//! on every system.

use std::path::PathBuf;
use std::sync::Arc;

/// Bundled font. Also used by the PDF export.
pub const BUNDLED_FONT: &[u8] = include_bytes!("../assets/fonts/DejaVuSans.ttf");
pub const BUNDLED_FONT_NAME: &str = "DejaVuSans.ttf (bundled)";

/// Common system font paths, in order of preference.
pub fn system_font_candidates() -> Vec<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        vec![
            PathBuf::from(r"C:\Windows\Fonts\segoeui.ttf"),
            PathBuf::from(r"C:\Windows\Fonts\arial.ttf"),
            PathBuf::from(r"C:\Windows\Fonts\seguisym.ttf"),
            PathBuf::from(r"C:\Windows\Fonts\seguiemj.ttf"),
        ]
    }
    #[cfg(target_os = "macos")]
    {
        vec![
            PathBuf::from("/System/Library/Fonts/SFNS.ttf"),
            PathBuf::from("/System/Library/Fonts/Supplemental/Arial.ttf"),
            PathBuf::from("/System/Library/Fonts/Helvetica.ttc"),
            PathBuf::from("/Library/Fonts/Arial.ttf"),
        ]
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        vec![
            PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
            PathBuf::from("/usr/share/fonts/TTF/DejaVuSans.ttf"),
            PathBuf::from("/usr/share/fonts/dejavu/DejaVuSans.ttf"),
            PathBuf::from("/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf"),
            PathBuf::from("/usr/share/fonts/truetype/liberation2/LiberationSans-Regular.ttf"),
            PathBuf::from("/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf"),
            PathBuf::from("/usr/share/fonts/noto/NotoSans-Regular.ttf"),
            PathBuf::from("/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf"),
            PathBuf::from("/usr/share/fonts/truetype/freefont/FreeSans.ttf"),
        ]
    }
}

/// Find the first readable system font that parses as a font.
pub fn find_system_font() -> Option<(PathBuf, Vec<u8>)> {
    for path in system_font_candidates() {
        if let Ok(bytes) = std::fs::read(&path) {
            if ttf_parser::Face::parse(&bytes, 0).is_ok() {
                return Some((path, bytes));
            }
        }
    }
    None
}

/// Install the UI fonts on an egui context. Returns a label for the font in use.
pub fn install_fonts(ctx: &egui::Context) -> String {
    let mut fonts = egui::FontDefinitions::default();
    let mut label = BUNDLED_FONT_NAME.to_string();

    // Bundled font: always available as a fallback.
    fonts.font_data.insert(
        "bundled".to_string(),
        Arc::new(egui::FontData::from_static(BUNDLED_FONT)),
    );

    let system = find_system_font();
    let primary = if let Some((path, bytes)) = system {
        label = format!("{} (system)", path.display());
        fonts.font_data.insert(
            "system".to_string(),
            Arc::new(egui::FontData::from_owned(bytes)),
        );
        "system".to_string()
    } else {
        "bundled".to_string()
    };

    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        family.insert(0, primary.clone());
        if !family.iter().any(|f| f == "bundled") {
            family.push("bundled".to_string());
        }
    }
    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
        family.push(primary);
        if !family.iter().any(|f| f == "bundled") {
            family.push("bundled".to_string());
        }
    }

    ctx.set_fonts(fonts);
    label
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_font_is_a_valid_truetype_font() {
        let face = ttf_parser::Face::parse(BUNDLED_FONT, 0).expect("bundled font parses");
        assert!(face.units_per_em() > 0);
        assert!(face.glyph_index('A').is_some());
        assert!(face.glyph_index('0').is_some());
        assert!(face.glyph_index('$').is_some());
    }

    #[test]
    fn install_fonts_works_headless() {
        let ctx = egui::Context::default();
        let label = install_fonts(&ctx);
        assert!(!label.is_empty());
        // Run one frame so egui builds the font atlas.
        let _ = ctx.run(egui::RawInput::default(), |_| {});
    }
}
