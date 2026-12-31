//! Embedded GPUI `AssetSource` serving Forest Download's brand logo and
//! delegating built-in `gpui-kit` assets.

use std::borrow::Cow;
use std::sync::OnceLock;

use gpui_kit::{AssetSource, Result, SharedString};

#[derive(Clone, Copy, Debug, Default)]
pub struct AppAssets;

impl AppAssets {
    pub const LOGO_PATH: &'static str = "assets/logo.png";
}

const EMBEDDED_ASSETS: &[(&str, &[u8])] = &[(
    AppAssets::LOGO_PATH,
    include_bytes!("../../../../public/logo.png"),
)];

fn kit_assets() -> &'static gpui_kit::assets::Assets {
    static KIT_ASSETS: OnceLock<gpui_kit::assets::Assets> = OnceLock::new();
    KIT_ASSETS.get_or_init(|| gpui_kit::assets::Assets::new(""))
}

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, bytes)) = EMBEDDED_ASSETS.iter().find(|(p, _)| *p == path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        kit_assets().load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut results: Vec<SharedString> = EMBEDDED_ASSETS
            .iter()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::from(*p))
            .collect();
        results.extend(kit_assets().list(path)?);
        Ok(results)
    }
}
