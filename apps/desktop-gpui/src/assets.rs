//! The logo, compiled into the binary. The title bar shows it as a PNG rendered from
//! `assets/logo.svg`: GPUI draws SVG as a single-colour mask, which would lose the colours.

use std::sync::Arc;

use gpui_kit::*;

const LOGO_PNG: &[u8] = include_bytes!("../assets/logo-128.png");

/// The logo as a GPUI image. Build it once and clone the `Arc` into views.
pub fn logo() -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Png, LOGO_PNG.to_vec()))
}
