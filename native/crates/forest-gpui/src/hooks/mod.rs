pub mod use_mobile {
    use gpui_kit::Window;

    pub const MOBILE_BREAKPOINT: f32 = 768.0;

    #[inline]
    pub fn viewport_width(window: &Window) -> f32 {
        f32::from(window.viewport_size().width)
    }

    #[inline]
    pub fn is_mobile(window: &Window) -> bool {
        let w = viewport_width(window);
        if w <= 0.0 {
            return gpui_kit::is_mobile();
        }
        w < MOBILE_BREAKPOINT
    }
}

#[allow(unused_imports)]
pub use use_mobile::{MOBILE_BREAKPOINT, is_mobile, viewport_width};
