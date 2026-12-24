use std::borrow::Cow;
use std::sync::Arc;
use std::time::Instant;

use core_capture::CaptureTarget;

use super::*;

use crate::logging::log_debug;

pub(super) fn region_effects_active(view: &EditorView) -> bool {
    if !view.effects.active() {
        return false;
    }
    match view.inline.and_then(|inline| inline.capture) {
        Some(capture) => !matches!(capture.target, CaptureTarget::Window(_)),
        None => view.pin_target.is_some(),
    }
}

pub(super) fn stored_region_effects(view: &EditorView) -> RegionEffects {
    if region_effects_active(view) {
        view.effects
    } else {
        RegionEffects::default()
    }
}

pub(super) fn pin_effects(view: &EditorView) -> RegionEffects {
    let mut effects = stored_region_effects(view);
    if region_pin(view) {
        effects = effects.with_shadow();
    }
    effects
}

pub(super) fn region_pin(view: &EditorView) -> bool {
    view.pin_shadow_always
        || view
            .inline
            .and_then(|inline| inline.capture)
            .is_some_and(|capture| matches!(capture.target, CaptureTarget::Region(_)))
}

pub(super) fn pin_native_shadow(view: &EditorView) -> bool {
    view.inline.is_some()
        && view.inline.and_then(|inline| inline.capture).is_none()
        && view.pin_target.is_none()
}

pub(super) fn region_effects_scale(view: &EditorView) -> f32 {
    view.inline
        .and_then(|inline| inline.capture)
        .map(|capture| capture.scale)
        .unwrap_or(view.pin_effects_scale)
        .max(0.1)
}

pub(super) struct ExportInputs {
    pub(super) document: AnnotationDocument,
    pub(super) frame: Arc<RgbaFrame>,
    pub(super) effects: RegionEffects,
    pub(super) effects_active: bool,
    pub(super) pin_effects: RegionEffects,
    pub(super) scale: f32,
    pub(super) record_history: bool,
    pub(super) region_pin: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RenderMode {
    Standard,
    PinOnly,
    Both,
}

pub(super) struct Rendered {
    pub(super) document: AnnotationDocument,
    pub(super) standard: Option<Arc<RgbaFrame>>,
    pub(super) pin: Option<RgbaFrame>,
    pub(super) hash: Option<u64>,
    pub(super) history: Option<Vec<u8>>,
    pub(super) record_history: bool,
    pub(super) pin_shadow: Option<crate::capture_history::HistoryPinShadow>,
    pub(super) scale: f32,
    pub(super) pin_padding: u32,
    pub(super) stored_effects: RegionEffects,
    pub(super) region_pin: bool,
}

pub(super) fn export_inputs(view: &EditorView) -> ExportInputs {
    ExportInputs {
        document: view.action_document(),
        frame: view.frame.clone(),
        effects: view.effects,
        effects_active: region_effects_active(view),
        pin_effects: pin_effects(view),
        scale: region_effects_scale(view),
        record_history: view.pin_target.is_none(),
        region_pin: region_pin(view),
    }
}

pub(super) fn render(
    inputs: ExportInputs,
    mode: RenderMode,
) -> Result<Rendered, core_annotate::RasterError> {
    let started = Instant::now();
    let scale = inputs.scale;
    let pin_effects = inputs.pin_effects;
    let pin_padding = pin_effects.padding(scale);
    let effects_active = inputs.effects_active;
    let record_history = inputs.record_history;
    let pin_shadow = history_pin_shadow(&inputs, scale);
    let stored_effects = if effects_active {
        inputs.effects
    } else {
        RegionEffects::default()
    };
    let region_pin = inputs.region_pin;
    let document = inputs.document;
    let raw = core_annotate::rasterize_cow(&document, &inputs.frame)?;
    let export = if effects_active && mode != RenderMode::PinOnly {
        Some(inputs.effects.apply_ref(&raw, scale))
    } else {
        None
    };
    let hash = (matches!(mode, RenderMode::Standard | RenderMode::Both))
        .then(|| crate::capture_history::hash_frame(export.as_ref().unwrap_or(&raw)));
    let history = if mode == RenderMode::Both && record_history {
        crate::image_util::encode_png(export.as_ref().unwrap_or(&raw)).ok()
    } else {
        None
    };
    let (standard, pin) = match mode {
        RenderMode::Standard => {
            let standard = match export {
                Some(export) => Arc::new(export),
                None => match raw {
                    Cow::Borrowed(_) => Arc::clone(&inputs.frame),
                    Cow::Owned(frame) => Arc::new(frame),
                },
            };
            (Some(standard), None)
        }
        RenderMode::PinOnly => (
            None,
            Some(if pin_effects.active() {
                pin_effects.apply(raw.into_owned(), scale)
            } else {
                raw.into_owned()
            }),
        ),
        RenderMode::Both => {
            let pin = match export {
                Some(export) if effects_active && pin_effects == inputs.effects => {
                    drop(raw);
                    export
                }
                export => {
                    drop(export);
                    if pin_effects.active() {
                        pin_effects.apply(raw.into_owned(), scale)
                    } else {
                        raw.into_owned()
                    }
                }
            };
            (None, Some(pin))
        }
    };
    let (width, height) = match pin.as_ref().or(standard.as_deref()) {
        Some(frame) => (frame.width(), frame.height()),
        None => (0, 0),
    };
    log_debug!(
        "editor",
        "render_export mode={mode:?} duration_ms={} size={}x{} scale={scale:.2} history={}",
        started.elapsed().as_millis(),
        width,
        height,
        history.is_some()
    );
    Ok(Rendered {
        document,
        standard,
        pin,
        hash,
        history,
        record_history,
        pin_shadow,
        scale,
        pin_padding,
        stored_effects,
        region_pin,
    })
}

fn history_pin_shadow(
    inputs: &ExportInputs,
    scale: f32,
) -> Option<crate::capture_history::HistoryPinShadow> {
    (inputs.record_history && inputs.region_pin && !inputs.effects.shadow).then_some(
        crate::capture_history::HistoryPinShadow {
            corner_radius: inputs.effects.corner_radius,
            scale,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::{ExportInputs, RenderMode, render};
    use crate::effects::RegionEffects;
    use core_annotate::AnnotationDocument;
    use core_types::{PhysicalSize, RgbaFrame};
    use std::sync::Arc;

    fn inputs(effects: RegionEffects, pin_effects: RegionEffects) -> ExportInputs {
        let frame = RgbaFrame::from_pixels(12, 12, vec![32; 12 * 12 * 4]).unwrap();
        ExportInputs {
            document: AnnotationDocument::new(PhysicalSize::new(12, 12)),
            frame: Arc::new(frame),
            effects,
            effects_active: effects.active(),
            pin_effects,
            scale: 1.0,
            record_history: true,
            region_pin: false,
        }
    }

    #[test]
    fn standard_mode_returns_only_the_export_image() {
        let rendered = render(
            inputs(RegionEffects::default(), RegionEffects::default()),
            RenderMode::Standard,
        )
        .unwrap();
        assert!(rendered.standard.is_some());
        assert!(rendered.pin.is_none());
        assert!(rendered.hash.is_some());
        assert!(rendered.history.is_none());
    }

    #[test]
    fn standard_mode_reuses_the_source_frame_without_annotations_or_effects() {
        let source = inputs(RegionEffects::default(), RegionEffects::default());
        let frame = Arc::clone(&source.frame);
        let rendered = render(source, RenderMode::Standard).unwrap();
        let standard = rendered.standard.expect("standard render output");
        assert!(Arc::ptr_eq(&frame, &standard));
    }

    #[test]
    fn pin_only_mode_skips_the_export_image_and_hash() {
        let rendered = render(
            inputs(RegionEffects::default(), RegionEffects::default()),
            RenderMode::PinOnly,
        )
        .unwrap();
        assert!(rendered.standard.is_none());
        assert!(rendered.pin.is_some());
        assert!(rendered.hash.is_none());
    }

    #[test]
    fn pin_only_applies_pin_effects_independently() {
        let effects = RegionEffects::default();
        let pin_effects = RegionEffects {
            corner_radius: 0,
            shadow: true,
        };
        let rendered = render(inputs(effects, pin_effects), RenderMode::PinOnly).unwrap();
        let pin = rendered.pin.expect("pin render output");
        assert!(pin.width() > 12);
    }

    #[test]
    fn both_mode_hashes_the_export_and_encodes_history() {
        let effects = RegionEffects {
            corner_radius: 4,
            shadow: true,
        };
        let source = inputs(effects, effects);
        let expected = effects.apply((*source.frame).clone(), 1.0);
        let expected_hash = crate::capture_history::hash_frame(&expected);
        let rendered = render(source, RenderMode::Both).unwrap();
        assert_eq!(rendered.hash, Some(expected_hash));
        assert!(rendered.history.is_some());
        let pin = rendered.pin.expect("pin render output");
        assert!(pin.width() > 12);
    }

    #[test]
    fn both_mode_skips_history_when_not_requested() {
        let mut source = inputs(RegionEffects::default(), RegionEffects::default());
        source.record_history = false;
        let rendered = render(source, RenderMode::Both).unwrap();
        assert!(rendered.history.is_none());
        let pin = rendered.pin.expect("pin render output");
        assert_eq!((pin.width(), pin.height()), (12, 12));
    }

    #[test]
    fn both_keeps_the_export_unpadded_when_pin_adds_shadow() {
        let pin_effects = RegionEffects {
            corner_radius: 0,
            shadow: true,
        };
        let source = inputs(RegionEffects::default(), pin_effects);
        let expected_hash = crate::capture_history::hash_frame(&source.frame);
        let rendered = render(source, RenderMode::Both).unwrap();
        assert_eq!(rendered.hash, Some(expected_hash));
        assert!(rendered.history.is_some());
        let pin = rendered.pin.expect("pin render output");
        assert!(pin.width() > 12);
    }
}
