//! Pictures from files, which the branding and the catalog name.

use std::future::Future;
use std::path::Path;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use bootc_shared::branding::{LogoSource, logo_source};
use bootc_shared::offline;
use rune_dux::rune::image::{ImageLimits, decode_rgba_scaled};
use rune_dux::rune::{El, Pixels, SurfaceFit, SvgRasterOptions, el, svg_rgba_with_options};

/// The most pixels a picture has along its longer side.
const MOST: u32 = 1120;

/// The pixels of a picture: how wide, how high, and what is in it.
pub type Raw = (u32, u32, Vec<u8>);

/// Reads the picture in a file, which can be SVG or anything Rune decodes.
pub fn read(path: &Path) -> Option<Raw> {
    let bytes = std::fs::read(path).ok()?;
    if path.extension().is_some_and(|e| e == "svg") {
        return svg_rgba_with_options(&bytes, &SvgRasterOptions::new(MOST)).ok();
    }
    let mut decoded = pin!(decode_rgba_scaled(bytes, MOST, ImageLimits::new()));
    // Outside of a browser it waits for nothing.
    match decoded
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(picture) => picture.ok(),
        Poll::Pending => None,
    }
}

/// The logo in the branding when it is a file, or an icon of the desktop.
pub fn logo(spec: &str) -> Option<Raw> {
    match logo_source(spec, offline::in_flatpak()) {
        LogoSource::File(path) => read(Path::new(&path)),
        LogoSource::Theme(name) => {
            let data = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
            let shared = ["/usr/share", "/run/host/usr/share"];
            let mut folders = data.split(':').filter(|d| !d.is_empty()).chain(shared);
            folders.find_map(|folder| {
                let icons = Path::new(folder).join("icons/hicolor");
                let svg = icons.join(format!("scalable/apps/{name}.svg"));
                let png = icons.join(format!("256x256/apps/{name}.png"));
                read(&svg).or_else(|| read(&png))
            })
        }
        LogoSource::None => None,
    }
}

pub fn pixels((width, height, rgba): Raw) -> Pixels {
    Pixels::from_rgba(width, height, rgba)
}

/// The picture as large as fits.
pub fn fitted(picture: &Pixels) -> El {
    el().pixels_fit(picture, SurfaceFit::Fit).a11y_hidden()
}
