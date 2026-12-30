use std::sync::Arc;

use super::*;

#[derive(Clone, PartialEq)]
struct SpotlightKey {
    size: PhysicalSize,
    holes: Vec<(PhysicalRect, f32)>,
    intensity: u8,
}

#[derive(Default)]
pub(super) struct SpotlightCache {
    key: Option<SpotlightKey>,
    image: Option<Arc<RenderImage>>,
}

impl SpotlightCache {
    pub(super) fn image(
        &mut self,
        size: PhysicalSize,
        holes: &[(PhysicalRect, f32)],
        intensity: u8,
        cx: &mut Context<EditorView>,
    ) -> Option<Arc<RenderImage>> {
        let key = SpotlightKey {
            size,
            holes: holes.to_vec(),
            intensity,
        };
        if self.key.as_ref() == Some(&key)
            && let Some(image) = &self.image
        {
            return Some(image.clone());
        }
        let image = core_annotate::spotlight_dim_frame(size, holes, intensity)
            .map(image_util::render_image);
        let old = std::mem::replace(&mut self.image, image.clone());
        self.key = image.as_ref().map(|_| key);
        if let Some(old) = old {
            cx.defer(move |cx| {
                cx.drop_image(old, None);
            });
        }
        image
    }

    pub(super) fn clear(&mut self, cx: &mut App) {
        let old = self.image.take();
        self.key = None;
        if let Some(old) = old {
            cx.defer(move |cx| {
                cx.drop_image(old, None);
            });
        }
    }

    pub(super) fn drop_images(&mut self, cx: &mut App) {
        self.clear(cx);
    }

    pub(super) fn drop_images_in_window(&mut self, window: &mut Window) {
        let old = self.image.take();
        self.key = None;
        if let Some(old) = old
            && let Err(error) = window.drop_image(old)
        {
            crate::logging::log_warn!(
                "editor",
                "failed to release previous spotlight image: {error}"
            );
        }
    }

    pub(super) fn drop_images_now(&mut self, cx: &mut App) {
        let old = self.image.take();
        self.key = None;
        if let Some(old) = old {
            cx.drop_image(old, None);
        }
    }
}
