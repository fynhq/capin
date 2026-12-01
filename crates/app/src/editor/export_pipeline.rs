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
    pub(super) pin_shadow_always: bool,
    pub(super) region_pin: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RenderMode {
    Standard,
    PinOnly,
    Both,
}

pub(super) enum RenderedOutput {
    Standard(RgbaFrame),
    Pin(RgbaFrame),
    Both { export: RgbaFrame, pin: RgbaFrame },
}

pub(super) struct RenderedExport {
    pub(super) document: AnnotationDocument,
    pub(super) output: RenderedOutput,
    pub(super) hash: Option<u64>,
    pub(super) record_history: bool,
    pub(super) pin_shadow: Option<crate::capture_history::HistoryPinShadow>,
    pub(super) scale: f32,
    pub(super) pin_padding: u32,
    pub(super) stored_effects: RegionEffects,
    pub(super) pin_shadow_always: bool,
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
        pin_shadow_always: region_pin(view),
        region_pin: region_pin(view),
    }
}

pub(super) fn render_inputs(
    inputs: ExportInputs,
    mode: RenderMode,
) -> Result<RenderedExport, core_annotate::RasterError> {
    let started = Instant::now();
    let raw = rasterize(&inputs.document, &inputs.frame)?;
    let scale = inputs.scale;
    let pin_effects = inputs.pin_effects;
    let pin_padding = pin_effects.padding(scale);
    let effects_active = inputs.effects_active;
    let output = match mode {
        RenderMode::Standard => {
            RenderedOutput::Standard(apply_effects(raw, inputs.effects, effects_active, scale))
        }
        RenderMode::PinOnly => {
            RenderedOutput::Pin(apply_effects(raw, pin_effects, pin_effects.active(), scale))
        }
        RenderMode::Both if effects_active && inputs.effects == pin_effects => {
            let composed = inputs.effects.apply(raw, scale);
            RenderedOutput::Both {
                export: composed.clone(),
                pin: composed,
            }
        }
        RenderMode::Both => {
            let export = if effects_active {
                inputs.effects.apply(raw.clone(), scale)
            } else {
                raw.clone()
            };
            let pin = if pin_effects.active() {
                pin_effects.apply(raw, scale)
            } else {
                raw
            };
            RenderedOutput::Both { export, pin }
        }
    };
    let hash = match &output {
        RenderedOutput::Standard(frame) | RenderedOutput::Both { export: frame, .. } => {
            Some(crate::capture_history::hash_frame(frame))
        }
        RenderedOutput::Pin(_) => None,
    };
    let pin_shadow = (inputs.record_history && inputs.region_pin && !inputs.effects.shadow)
        .then_some(crate::capture_history::HistoryPinShadow {
            corner_radius: inputs.effects.corner_radius,
            scale,
        });
    let (width, height) = match &output {
        RenderedOutput::Standard(frame) | RenderedOutput::Pin(frame) => {
            (frame.width(), frame.height())
        }
        RenderedOutput::Both { export, .. } => (export.width(), export.height()),
    };
    log_debug!(
        "editor",
        "render_export mode={mode:?} duration_ms={} size={}x{}",
        started.elapsed().as_millis(),
        width,
        height
    );
    Ok(RenderedExport {
        document: inputs.document,
        output,
        hash,
        record_history: inputs.record_history,
        pin_shadow,
        scale,
        pin_padding,
        stored_effects: if effects_active {
            inputs.effects
        } else {
            RegionEffects::default()
        },
        pin_shadow_always: inputs.pin_shadow_always,
    })
}

fn apply_effects(frame: RgbaFrame, effects: RegionEffects, active: bool, scale: f32) -> RgbaFrame {
    if active {
        effects.apply(frame, scale)
    } else {
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::{ExportInputs, RenderMode, RenderedOutput, render_inputs};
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
            pin_shadow_always: false,
            region_pin: false,
        }
    }

    #[test]
    fn standard_mode_returns_only_the_export_image() {
        let rendered = render_inputs(
            inputs(RegionEffects::default(), RegionEffects::default()),
            RenderMode::Standard,
        )
        .unwrap();
        assert!(matches!(rendered.output, RenderedOutput::Standard(_)));
        assert!(rendered.hash.is_some());
    }

    #[test]
    fn pin_only_mode_skips_the_export_image_and_hash() {
        let rendered = render_inputs(
            inputs(RegionEffects::default(), RegionEffects::default()),
            RenderMode::PinOnly,
        )
        .unwrap();
        assert!(matches!(rendered.output, RenderedOutput::Pin(_)));
        assert!(rendered.hash.is_none());
    }

    #[test]
    fn both_mode_returns_two_images_and_hashes_the_export() {
        let effects = RegionEffects {
            corner_radius: 4,
            shadow: true,
        };
        let rendered = render_inputs(inputs(effects, effects), RenderMode::Both).unwrap();
        let RenderedOutput::Both { export, pin } = rendered.output else {
            panic!("expected both render outputs");
        };
        assert_eq!(export, pin);
        assert!(rendered.hash.is_some());
    }

    #[test]
    fn pin_only_applies_pin_effects_independently() {
        let effects = RegionEffects::default();
        let pin_effects = RegionEffects {
            corner_radius: 0,
            shadow: true,
        };
        let rendered = render_inputs(inputs(effects, pin_effects), RenderMode::PinOnly).unwrap();
        let RenderedOutput::Pin(pin) = rendered.output else {
            panic!("expected pin render output");
        };
        assert!(pin.width() > 12);
        assert!(pin.height() > 12);
    }
}
