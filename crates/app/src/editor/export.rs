use std::sync::Arc;
use std::time::Instant;

use super::export_pipeline::{RenderMode, Rendered};
use super::*;

struct PreparedExport {
    output: Option<Arc<RgbaFrame>>,
    bytes: Option<Vec<u8>>,
    path: Option<std::path::PathBuf>,
    hash: u64,
    record_history: bool,
    pin_shadow: Option<crate::capture_history::HistoryPinShadow>,
    scale: f32,
}

struct PreparedPin {
    document: AnnotationDocument,
    export: Option<Vec<u8>>,
    pin: RgbaFrame,
    hash: u64,
    pin_shadow: Option<crate::capture_history::HistoryPinShadow>,
    scale: f32,
    pin_padding: u32,
    stored_effects: RegionEffects,
    pin_shadow_always: bool,
}

struct PreparedPinUpdate {
    document: AnnotationDocument,
    pin: RgbaFrame,
    scale: f32,
    pin_padding: u32,
    stored_effects: RegionEffects,
    pin_shadow_always: bool,
}

fn refresh_failed(
    view: &mut EditorView,
    error: impl std::fmt::Display,
    cx: &mut Context<EditorView>,
) {
    view.show_status(
        format!(
            "{} {}",
            t(settings_state::get().language, "editor.refresh_failed"),
            error
        ),
        cx,
    );
}

fn refresh_status(size_changed: bool) -> &'static str {
    if size_changed {
        "editor.refreshed_size_changed"
    } else {
        "editor.refreshed"
    }
}

impl EditorView {
    pub(super) fn refresh_full_canvas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(capture) = self.inline.and_then(|inline| inline.capture) else {
            return;
        };
        let monitor = capture.region.monitor;
        let region_target = matches!(capture.target, CaptureTarget::Region(_));
        let mut backend = platform_capture::platform_backend();
        let captured = if settings_state::get().capture_cursor {
            backend.capture_with_cursor(CaptureTarget::Monitor(monitor))
        } else {
            backend.capture(CaptureTarget::Monitor(monitor))
        };
        let frame = match captured {
            Ok(frame) => frame,
            Err(error) => {
                refresh_failed(self, error, cx);
                return;
            }
        };
        let new_size = PhysicalSize::new(frame.width(), frame.height());
        let size_changed = new_size != self.image_size;
        let image = image_util::render_image(frame);
        let old_image = std::mem::replace(&mut self.image, image);
        self.blur_cache.drop_images_in_window(window);
        self.spotlight_cache.drop_images_in_window(window);
        self.images_released = false;
        if let Err(error) = window.drop_image(old_image) {
            crate::logging::log_warn!("editor", "failed to release previous frame image: {error}");
        }
        if size_changed {
            self.image_size = new_size;
            self.document = AnnotationDocument::new(new_size);
            self.state.clear_history();
            self.text_edit = None;
            self.draft = None;
            self.move_draft = None;
            self.resize_draft = None;
            self.crop_mode = false;
            self.crop_draft = None;
            self.polyline_draft = None;
            self.region_adjust.cancel();
            self.selection_hover = SelectionHover::None;
            self.document.select(None);
            if let Some(inline) = self.inline.as_mut()
                && let Some(capture) = inline.capture.as_mut()
            {
                if region_target {
                    let width = capture.region.rect.size.width.min(new_size.width);
                    let height = capture.region.rect.size.height.min(new_size.height);
                    let x = capture
                        .region
                        .rect
                        .origin
                        .x
                        .clamp(0, (new_size.width - width) as i32);
                    let y = capture
                        .region
                        .rect
                        .origin
                        .y
                        .clamp(0, (new_size.height - height) as i32);
                    capture.region = CaptureRegion::new(
                        capture.region.monitor,
                        PhysicalRect::new(x, y, width, height),
                    );
                } else {
                    capture.region = CaptureRegion::new(
                        capture.region.monitor,
                        PhysicalRect::new(0, 0, new_size.width, new_size.height),
                    );
                }
                capture.target = if region_target {
                    CaptureTarget::Region(capture.region)
                } else {
                    CaptureTarget::Monitor(monitor)
                };
            }
            if let Some(inline) = &self.inline {
                self.ui_scale =
                    fit_ui_scale(new_size.width, f32::from(inline.image_rect.size.width));
            }
        }
        if let Some(selection) = self.full_selection()
            && let Some(cropped) = image_util::cropped_rgba(&self.image, selection)
        {
            self.frame = Arc::new(cropped);
        }
        self.show_status(
            t(settings_state::get().language, refresh_status(size_changed)).to_owned(),
            cx,
        );
    }

    pub(super) fn refresh_capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.full_canvas.is_some() {
            self.refresh_full_canvas(window, cx);
            return;
        }
        let Some(capture) = self.inline.and_then(|inline| inline.capture) else {
            return;
        };
        let frame = match crate::window_frame::capture_refresh_frame(
            capture.target,
            capture.scale,
            settings_state::get().capture_cursor,
        ) {
            Ok(frame) => frame,
            Err(error) => {
                refresh_failed(self, error, cx);
                return;
            }
        };
        if matches!(capture.target, CaptureTarget::Region(_))
            && let Ok(source) = platform_capture::platform_backend()
                .capture(CaptureTarget::Monitor(capture.region.monitor))
            && let Some(previous) = self.region_source.replace(image_util::render_image(source))
            && let Err(error) = window.drop_image(previous)
        {
            crate::logging::log_warn!(
                "editor",
                "failed to release previous region source image: {error}"
            );
        }
        let image_size = PhysicalSize::new(frame.width(), frame.height());
        let size_changed = image_size != self.image_size;
        self.frame = Arc::new(frame);
        self.image_size = image_size;
        self.refresh_frame_images_in_window(window);
        if size_changed {
            self.document = AnnotationDocument::new(image_size);
            self.state.clear_history();
            self.text_edit = None;
            self.draft = None;
            self.move_draft = None;
            self.resize_draft = None;
            self.crop_mode = false;
            self.crop_draft = None;
            self.polyline_draft = None;
        }
        let image_size = self.image_size;
        if let Some(inline) = self.inline.as_mut() {
            let scale = capture.scale.max(0.1);
            let center_x = (capture.region.rect.origin.x as f32
                + capture.region.rect.size.width as f32 / 2.0)
                / scale;
            let center_y = (capture.region.rect.origin.y as f32
                + capture.region.rect.size.height as f32 / 2.0)
                / scale;
            let image_width = image_size.width as f32 / scale;
            let image_height = image_size.height as f32 / scale;
            inline.image_rect = Bounds {
                origin: point(
                    px(center_x - image_width / 2.0),
                    px(center_y - image_height / 2.0),
                ),
                size: size(px(image_width), px(image_height)),
            };
        }
        self.show_status(
            t(settings_state::get().language, refresh_status(size_changed)).to_owned(),
            cx,
        );
    }

    pub(crate) fn pin(&mut self, cx: &mut Context<Self>) {
        self.commit_text(cx);
        if self.export_in_flight {
            return;
        }
        let inline_host = self.inline;
        let selection_bounds = self.full_selection_screen_bounds();
        let image_size = self.image_size;
        let native_shadow = export_pipeline::pin_native_shadow(self);
        let shadow = self.effects.shadow;
        let edit_frame = self.frame.clone();
        let language = settings_state::get().language;
        let started = Instant::now();
        let inputs = export_pipeline::export_inputs(self);
        self.export_in_flight = true;
        cx.spawn(async move |this, cx| {
            let prepared = cx
                .background_executor()
                .spawn(async move {
                    let Rendered {
                        document,
                        pin,
                        hash,
                        history,
                        pin_shadow,
                        scale,
                        pin_padding,
                        stored_effects,
                        region_pin,
                        ..
                    } = export_pipeline::render(inputs, RenderMode::Both)
                        .map_err(|error| error.to_string())?;
                    let pin = pin.ok_or_else(|| "missing pin render output".to_owned())?;
                    let hash = hash.ok_or_else(|| "missing export hash".to_owned())?;
                    Ok::<_, String>(PreparedPin {
                        document,
                        export: history,
                        pin,
                        hash,
                        pin_shadow,
                        scale,
                        pin_padding,
                        stored_effects,
                        pin_shadow_always: region_pin,
                    })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.export_in_flight = false;
                let prepared = match prepared {
                    Ok(prepared) => prepared,
                    Err(error) => {
                        this.show_status(
                            format!("{}{}", t(language, "editor.export_failed"), error),
                            cx,
                        );
                        cx.notify();
                        return;
                    }
                };
                let PreparedPin {
                    document,
                    export,
                    pin,
                    hash,
                    pin_shadow,
                    scale,
                    pin_padding,
                    stored_effects,
                    pin_shadow_always,
                } = prepared;
                let export_padding = if shadow { 0 } else { pin_padding };
                let placement = pin_placement(
                    inline_host,
                    selection_bounds,
                    image_size,
                    pin.width(),
                    pin.height(),
                );
                let monitor = inline_host
                    .and_then(|inline| inline.capture)
                    .map(|capture| capture.region.monitor)
                    .or_else(|| {
                        inline_host
                            .and_then(|inline| inline.display)
                            .map(|display| MonitorId::from_raw(u64::from(display)))
                    });
                let standalone_handle = if this.standalone_window() {
                    crate::editor::window_handle_for(&cx.entity())
                } else {
                    None
                };
                if inline_host.is_some() {
                    this.release_images(cx);
                }
                let handles = cx.windows();
                let edit_state = crate::pin::PinEditState::new(
                    edit_frame,
                    document,
                    stored_effects,
                    pin_shadow_always,
                    pin_padding,
                    scale,
                );
                cx.defer(move |cx| {
                    if inline_host.is_some() {
                        crate::windows::close_capture_auxiliary(cx, handles);
                        if let Some(handle) = standalone_handle {
                            let _ = handle.update(cx, |_, window, _| window.remove_window());
                        }
                    }
                    if let Some(bytes) = export {
                        crate::capture_history::record_png_bytes(
                            &bytes,
                            hash,
                            pin_shadow,
                            Some(scale),
                            native_shadow,
                        );
                    }
                    let id = if let Some((bounds, zoom)) = placement {
                        crate::pin::open_frame_at_with_hash(
                            pin,
                            bounds,
                            zoom,
                            hash,
                            monitor,
                            native_shadow,
                            cx,
                        )
                    } else {
                        crate::pin::open_frame_with_hash(pin, hash, native_shadow, cx)
                    };
                    if let Some(id) = id {
                        crate::pin::set_edit_state(id, edit_state);
                        crate::pin::set_export_padding(id, export_padding);
                    }
                });
                log_info!(
                    "editor",
                    "pin requested duration_ms={}",
                    started.elapsed().as_millis()
                );
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn export(&mut self, action: ExportAction, cx: &mut Context<Self>) {
        self.commit_text(cx);
        let copy = matches!(action, ExportAction::Copy);
        if !copy && self.pin_target.is_some() {
            export_pin_update(self, cx);
            return;
        }
        if self.export_in_flight {
            return;
        }
        self.export_in_flight = true;
        let started = Instant::now();
        let language = settings_state::get().language;
        let native_shadow = export_pipeline::pin_native_shadow(self);
        let inputs = export_pipeline::export_inputs(self);
        cx.spawn(async move |this, cx| {
            let rendered = cx
                .background_executor()
                .spawn(async move {
                    let rendered =
                        export_pipeline::render(inputs, RenderMode::Standard)
                            .map_err(|error| error.to_string())?;
                    let Rendered {
                        standard,
                        hash,
                        record_history,
                        pin_shadow,
                        scale,
                        ..
                    } = rendered;
                    let output =
                        standard.ok_or_else(|| "unexpected standard render output".to_owned())?;
                    let hash = hash.ok_or_else(|| "missing export hash".to_owned())?;
                    let (output, bytes, path) = if copy {
                        let bytes = image_util::encode_png(&output)
                            .map_err(|error| error.to_string())?;
                        (Some(output), Some(bytes), None)
                    } else {
                        let path = crate::storage::save_png(&output)
                            .map_err(|error| error.to_string())?;
                        (None, None, Some(path))
                    };
                    Ok::<_, String>(PreparedExport {
                        output,
                        bytes,
                        path,
                        hash,
                        record_history,
                        pin_shadow,
                        scale,
                    })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.export_in_flight = false;
                let (copy_ok, save_ok, message) = match rendered {
                    Ok(PreparedExport {
                        output,
                        bytes,
                        path,
                        hash,
                        record_history,
                        pin_shadow,
                        scale,
                    }) => {
                        if let Some(bytes) = bytes {
                            if record_history {
                                crate::capture_history::record_png_bytes(
                                    &bytes,
                                    hash,
                                    pin_shadow,
                                    Some(scale),
                                    native_shadow,
                                );
                            }
                            if let Some(output) = output.as_ref() {
                                image_util::copy_png_bytes(bytes, output, cx);
                            }
                            (true, false, t(language, "editor.copied").to_owned())
                        } else if let Some(path) = path {
                            if record_history {
                                crate::capture_history::record_png_file(
                                    &path,
                                    hash,
                                    pin_shadow,
                                    Some(scale),
                                    native_shadow,
                                );
                            }
                            (
                                false,
                                true,
                                format!("{} {}", t(language, "editor.saved"), path.display()),
                            )
                        } else {
                            (false, false, String::new())
                        }
                    }
                    Err(error) => {
                        let key = if copy {
                            "editor.copy_failed"
                        } else {
                            "editor.save_failed"
                        };
                        (false, false, format!("{}{}", t(language, key), error))
                    }
                };
                this.show_status(message, cx);
                let close = copy_ok || save_ok;
                log_info!(
                    "editor",
                    "export finished: action={action:?} duration_ms={} copy_ok={copy_ok} save_ok={save_ok} close={close}",
                    started.elapsed().as_millis()
                );
                if close && this.inline.is_some() {
                    this.close_after_action(cx);
                } else {
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

fn export_pin_update(view: &mut EditorView, cx: &mut Context<EditorView>) {
    if view.export_in_flight {
        return;
    }
    let started = Instant::now();
    let language = settings_state::get().language;
    let Some(pin_id) = view.pin_target else {
        view.show_status(t(language, "editor.pin_missing").to_owned(), cx);
        return;
    };
    let shadow = view.effects.shadow;
    let edit_frame = view.frame.clone();
    let inputs = export_pipeline::export_inputs(view);
    view.export_in_flight = true;
    cx.spawn(async move |this, cx| {
        let prepared = cx
            .background_executor()
            .spawn(async move {
                let rendered = export_pipeline::render(inputs, RenderMode::PinOnly)
                    .map_err(|error| error.to_string())?;
                let Rendered {
                    document,
                    pin,
                    scale,
                    pin_padding,
                    stored_effects,
                    region_pin,
                    ..
                } = rendered;
                let pin = pin.ok_or_else(|| "unexpected pin render output".to_owned())?;
                Ok::<_, String>(PreparedPinUpdate {
                    document,
                    pin,
                    scale,
                    pin_padding,
                    stored_effects,
                    pin_shadow_always: region_pin,
                })
            })
            .await;
        let _ = this.update(cx, |this, cx| {
            this.export_in_flight = false;
            let (pin_ok, message) = match prepared {
                Ok(PreparedPinUpdate {
                    document,
                    pin,
                    scale,
                    pin_padding,
                    stored_effects,
                    pin_shadow_always,
                }) => {
                    let edit_state = crate::pin::PinEditState::new(
                        edit_frame,
                        document,
                        stored_effects,
                        pin_shadow_always,
                        pin_padding,
                        scale,
                    );
                    if crate::pin::replace_image_with_edit_state(pin_id, pin, edit_state, cx) {
                        let export_padding = if shadow { 0 } else { pin_padding };
                        crate::pin::set_export_padding(pin_id, export_padding);
                        (true, t(language, "editor.pin_updated").to_owned())
                    } else {
                        (false, t(language, "editor.pin_missing").to_owned())
                    }
                }
                Err(error) => (
                    false,
                    format!("{}{}", t(language, "editor.export_failed"), error),
                ),
            };
            this.show_status(message, cx);
            log_info!(
                "editor",
                "export finished: action=PinUpdate duration_ms={} pin_ok={pin_ok}",
                started.elapsed().as_millis()
            );
            if pin_ok && this.inline.is_some() {
                this.close_after_action(cx);
            } else {
                cx.notify();
            }
        });
    })
    .detach();
}

pub(super) fn start_scroll_capture(view: &mut EditorView, cx: &mut Context<EditorView>) {
    let Some(capture) = view.inline.and_then(|inline| inline.capture) else {
        return;
    };
    if !crate::scroll::supports_target(capture.target) {
        let language = settings_state::get().language;
        view.show_status(t(language, "scroll.region_only").to_owned(), cx);
        return;
    }
    view.commit_text(cx);
    let first_frame = Arc::clone(&view.frame);
    let handles = cx.windows();
    cx.defer(move |cx| {
        crate::windows::close_capture_auxiliary(cx, handles);
        crate::scroll::open_session(capture.region, first_frame, cx);
    });
}

pub(super) fn start_recording(view: &mut EditorView, cx: &mut Context<EditorView>) {
    let Some(capture) = view.inline.and_then(|inline| inline.capture) else {
        return;
    };
    if crate::record::has_active() {
        let language = settings_state::get().language;
        view.show_status(t(language, "record.already_active").to_owned(), cx);
        return;
    }
    view.commit_text(cx);
    let handles = cx.windows();
    cx.defer(move |cx| {
        crate::windows::close_capture_auxiliary(cx, handles);
        let _ = crate::record::start(capture.target, cx);
    });
}
