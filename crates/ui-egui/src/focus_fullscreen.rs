//! Explicit fullscreen-state authority for the exact rendered native viewport.
//!
//! Pinned winit X11/Windows getters return app-requested/cached state; that
//! cannot establish that fullscreen belonged to this Focus view. Wayland's
//! getter derives from compositor configure, AppKit from native fullscreen
//! notifications. Only an actual root handle identifies those backends here;
//! environment guesses, monitor geometry and an immediate child host's
//! metadata are not authority. Live platform verification remains separate.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Capability {
    #[default]
    LocalOnly,
    NativeReported,
}

#[derive(Clone, Copy)]
struct Receipt {
    frame: u64,
    pass: u64,
    capability: Capability,
}

fn receipt_id() -> egui::Id {
    egui::Id::unique("pho-docs-root-native-focus-capability")
}

fn classify(raw: Option<RawWindowHandle>) -> Capability {
    match raw {
        Some(RawWindowHandle::Wayland(_) | RawWindowHandle::AppKit(_)) => Capability::NativeReported,
        _ => Capability::LocalOnly,
    }
}

/// The real eframe Frame is associated with the rendered root viewport. A
/// child immediate viewport has no equivalent exact handle in this shell.
pub(crate) fn record_root(ctx: &egui::Context, window: &impl HasWindowHandle) {
    if ctx.viewport_id() != egui::ViewportId::ROOT {
        return;
    }
    stamp_root(ctx, classify(window.window_handle().ok().map(|handle| handle.as_raw())));
}

fn stamp_root(ctx: &egui::Context, capability: Capability) {
    let receipt = Receipt { frame: ctx.cumulative_frame_nr(), pass: ctx.cumulative_pass_nr(), capability };
    ctx.data_mut(|data| data.insert_temp(receipt_id(), receipt));
}

pub(crate) fn current(ctx: &egui::Context, viewport: egui::ViewportId) -> Capability {
    if viewport != egui::ViewportId::ROOT || ctx.viewport_id() != viewport {
        return Capability::LocalOnly;
    }
    ctx.data(|data| data.get_temp::<Receipt>(receipt_id()))
        .filter(|receipt| receipt.frame == ctx.cumulative_frame_nr() && receipt.pass == ctx.cumulative_pass_nr())
        .map_or(Capability::LocalOnly, |receipt| receipt.capability)
}

#[cfg(test)]
pub(crate) fn test_stamp_root(ctx: &egui::Context, capability: Capability) {
    stamp_root(ctx, capability);
}

#[cfg(test)]
mod tests {
    use super::*;
    use raw_window_handle::{AppKitWindowHandle, WaylandWindowHandle, Win32WindowHandle, XcbWindowHandle, XlibWindowHandle};
    use std::num::{NonZeroIsize, NonZeroU32};
    use std::ptr::NonNull;

    #[test]
    fn focus_fullscreen_only_known_native_reported_root_handles_qualify() {
        // Synthetic discriminants for classification only; no handles are
        // opened, dereferenced or used to issue any native requests.
        assert_eq!(classify(None), Capability::LocalOnly);
        assert_eq!(classify(Some(RawWindowHandle::Xlib(XlibWindowHandle::new(1)))), Capability::LocalOnly);
        assert_eq!(classify(Some(RawWindowHandle::Xcb(XcbWindowHandle::new(NonZeroU32::MIN)))), Capability::LocalOnly);
        assert_eq!(classify(Some(RawWindowHandle::Win32(Win32WindowHandle::new(NonZeroIsize::MIN)))), Capability::LocalOnly);
        assert_eq!(classify(Some(RawWindowHandle::Wayland(WaylandWindowHandle::new(NonNull::dangling())))), Capability::NativeReported);
        assert_eq!(classify(Some(RawWindowHandle::AppKit(AppKitWindowHandle::new(NonNull::dangling())))), Capability::NativeReported);
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {
            assert_eq!(current(&ctx, egui::ViewportId::ROOT), Capability::LocalOnly);
            test_stamp_root(&ctx, Capability::NativeReported);
            assert_eq!(current(&ctx, egui::ViewportId::ROOT), Capability::NativeReported);
            assert_eq!(current(&ctx, egui::ViewportId::from_hash_of("child")), Capability::LocalOnly);
        });
        output.textures_delta.clear();
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {
            assert_eq!(current(&ctx, egui::ViewportId::ROOT), Capability::LocalOnly, "prior-pass capability is not a current receipt");
        });
        output.textures_delta.clear();
    }
}
