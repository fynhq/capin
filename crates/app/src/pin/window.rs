use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::time::Instant;

use super::*;

use crate::logging::log_debug;

thread_local! {
    static RESTORE_IN_FLIGHT: Cell<bool> = const { Cell::new(false) };
    static RESTORE_PENDING: Cell<usize> = const { Cell::new(0) };
    static RESTORE_STARTED: Cell<Option<Instant>> = const { Cell::new(None) };
    static PIN_PENDING_RESTORE: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
}

struct RestoreGuard {
    armed: bool,
}

impl Drop for RestoreGuard {
    fn drop(&mut self) {
        if self.armed {
            RESTORE_IN_FLIGHT.with(|flag| flag.set(false));
        }
    }
}

fn finish_restore_open() {
    let remaining = RESTORE_PENDING.with(|pending| {
        let next = pending.get().saturating_sub(1);
        pending.set(next);
        next
    });
    if remaining > 0 {
        return;
    }
    RESTORE_IN_FLIGHT.with(|flag| flag.set(false));
    save_manifest();
    if let Some(started) = RESTORE_STARTED.with(|started| started.take()) {
        log_debug!(
            "pin",
            "restore completed duration_ms={}",
            started.elapsed().as_millis()
        );
    }
}

enum RestoreContent {
    Image { frame: RgbaFrame, hash: u64 },
    Text(String),
}

struct PlannedPin {
    entry: PersistedPin,
    content: RestoreContent,
    estimated_bytes: f64,
}

struct RestorePlan {
    ready: Vec<PlannedPin>,
    deferred: Vec<PersistedPin>,
}

pub(crate) fn restore(cx: &mut App) {
    if PINS.with(|pins| !pins.borrow().is_empty()) || RESTORE_IN_FLIGHT.with(Cell::get) {
        return;
    }
    let Some(directory) = crate::paths::pins_dir() else {
        return;
    };
    match manifest::load_clipboard_signatures(&directory) {
        Some(signatures) => {
            PIN_CLIPBOARD.with(|slot| slot.set(signatures.image));
            PIN_CLIPBOARD_TEXT.with(|slot| slot.set(signatures.text));
        }
        None => crate::pin::refresh_clipboard_signatures(cx),
    }
    let entries = manifest::load(&directory);
    if entries.is_empty() {
        return;
    }
    RESTORE_IN_FLIGHT.with(|flag| flag.set(true));
    let plan_directory = directory.clone();
    let started = Instant::now();
    cx.spawn(async move |cx| {
        let mut guard = RestoreGuard { armed: true };
        let plan = cx
            .background_executor()
            .spawn(async move { plan_restore(entries, &plan_directory) })
            .await;
        cx.update(|cx| apply_restore_plan(plan, &directory, started, cx));
        guard.armed = false;
    })
    .detach();
}

fn plan_restore(entries: Vec<PersistedPin>, directory: &Path) -> RestorePlan {
    let mut ready = Vec::new();
    let mut deferred = Vec::new();
    let mut restored_bytes = 0.0f64;
    for entry in entries {
        if !manifest::is_usable(&entry, directory) {
            continue;
        }
        if ready.len() >= MAX_RESTORED_PINS {
            deferred.push(entry);
            continue;
        }
        let window_bytes =
            f64::from(entry.width.max(1.0)) * f64::from(entry.height.max(1.0)) * 16.0;
        let content = match entry.kind.as_str() {
            "image" => {
                let Some(path) = image_path(&entry, directory) else {
                    continue;
                };
                let Some(size) = image_dimensions(&path) else {
                    continue;
                };
                let estimated_bytes =
                    window_bytes + f64::from(size.width) * f64::from(size.height) * 4.0;
                if !ready.is_empty()
                    && restored_bytes + estimated_bytes > MAX_RESTORE_ESTIMATED_BYTES
                {
                    deferred.push(entry);
                    continue;
                }
                let Some(frame) = image_util::load_frame(&path) else {
                    continue;
                };
                let hash = crate::capture_history::hash_frame(&frame);
                let estimated_bytes =
                    window_bytes + f64::from(frame.width()) * f64::from(frame.height()) * 4.0;
                restored_bytes += estimated_bytes;
                (RestoreContent::Image { frame, hash }, estimated_bytes)
            }
            "text" => {
                let Some(text) = entry.text.clone().filter(|text| !text.is_empty()) else {
                    continue;
                };
                if !ready.is_empty() && restored_bytes + window_bytes > MAX_RESTORE_ESTIMATED_BYTES
                {
                    deferred.push(entry);
                    continue;
                }
                restored_bytes += window_bytes;
                (RestoreContent::Text(text), window_bytes)
            }
            _ => continue,
        };
        let (content, estimated_bytes) = content;
        ready.push(PlannedPin {
            entry,
            content,
            estimated_bytes,
        });
    }
    RestorePlan { ready, deferred }
}

fn image_path(entry: &PersistedPin, directory: &Path) -> Option<PathBuf> {
    entry
        .image
        .as_deref()
        .and_then(|name| Path::new(name).file_name())
        .map(|name| directory.join(name))
}

fn image_dimensions(path: &Path) -> Option<PhysicalSize> {
    let reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let (width, height) = reader.into_dimensions().ok()?;
    Some(PhysicalSize::new(width, height))
}

fn apply_restore_plan(plan: RestorePlan, directory: &Path, started: Instant, cx: &mut App) {
    let ready_count = plan.ready.len();
    RESTORE_STARTED.with(|slot| slot.set(Some(started)));
    RESTORE_PENDING.with(|pending| pending.set(ready_count));
    for planned in plan.ready {
        let PlannedPin {
            entry,
            content,
            estimated_bytes,
        } = planned;
        let content = match content {
            RestoreContent::Image { frame, hash } => PinContent::from_frame_with_hash(frame, hash),
            RestoreContent::Text(text) => PinContent::Text(text),
        };
        let zoom = entry.zoom;
        let (width, height) = content.size(zoom);
        let display_id = saved_display_id(cx, entry.display);
        let bounds = clamp_to_display(
            cx,
            Bounds {
                origin: point(px(entry.x), px(entry.y)),
                size: size(px(width), px(height)),
            },
            display_id,
        );
        let existing_image = match &content {
            PinContent::Image { .. } => image_path(&entry, directory),
            _ => None,
        };
        let id = open_pin_inner(
            content,
            Some(entry.id),
            bounds,
            zoom,
            entry.opacity.clamp(0.2, 1.0),
            entry.click_through,
            existing_image,
            false,
            entry.shadow,
            display_id,
            true,
            cx,
        );
        if let Some(id) = id {
            set_export_padding(id, entry.export_padding);
            log_debug!(
                "pin",
                "restored pin={id} estimated_bytes={estimated_bytes:.0}"
            );
        }
    }
    DEFERRED_PINS.with(|pins| *pins.borrow_mut() = plan.deferred);
    if ready_count == 0 {
        finish_restore_open();
    }
}

pub(crate) fn set_edit_state(id: u64, edit_state: PinEditState) {
    let mut edit_state = Some(edit_state);
    let applied = PINS.with(|pins| {
        let mut pins = pins.borrow_mut();
        if let Some(state) = pins.get_mut(&id) {
            state.edit_state = edit_state.take();
            true
        } else {
            false
        }
    });
    if !applied && let Some(edit_state) = edit_state {
        PIN_PENDING_EDIT_STATE.with(|pending| {
            pending.borrow_mut().insert(id, edit_state);
        });
    }
}

pub(crate) fn set_export_padding(id: u64, padding: u32) {
    let applied = PINS.with(|pins| {
        let mut pins = pins.borrow_mut();
        if let Some(state) = pins.get_mut(&id) {
            state.export_padding = padding;
            true
        } else {
            false
        }
    });
    if !applied {
        PIN_PENDING_PADDING.with(|pending| {
            pending.borrow_mut().insert(id, padding);
        });
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn open_pin_inner(
    content: PinContent,
    id: Option<u64>,
    bounds: Bounds<Pixels>,
    zoom: f32,
    opacity: f32,
    click_through: bool,
    existing_image: Option<PathBuf>,
    persist: bool,
    native_shadow: bool,
    display_id: Option<DisplayId>,
    defer_ocr: bool,
    cx: &mut App,
) -> Option<u64> {
    let display_id = display_id.or_else(|| cx.primary_display().map(|display| display.id()));
    let display = pin_open_display_bounds(cx, bounds, display_id);
    let scale = pin_display::display_scale_for(display_id);
    let (bounds, zoom) = fit_pin_to_display(&content, bounds, zoom, display, scale);
    let values = Rc::new(RefCell::new(PinWindowState {
        zoom,
        opacity,
        click_through,
    }));
    let view_values = values.clone();
    let id = id.unwrap_or_else(next_pin_id);
    let kind = content.kind();
    let content_hash = content.hash();
    let had_existing_image = existing_image.is_some();
    let image_path = if let Some(path) = existing_image {
        Some(path)
    } else if let Some(frame) = content.frame() {
        save_pin_image(id, frame)
    } else {
        None
    };
    let initial_ocr_path = image_path.clone();
    let options = crate::aux_window::popup_options(
        "capin-pin",
        bounds,
        display_id,
        false,
        pin_window_kind(),
        WindowBackgroundAppearance::Transparent,
    );

    let content_for_view = content.clone();
    let cleanup_path = image_path.clone();
    if let Some(hash) = content_hash {
        PIN_PENDING_HASHES.with(|pending| {
            pending.borrow_mut().insert(id, hash);
        });
    }
    if !persist {
        PIN_PENDING_RESTORE.with(|pending| {
            pending.borrow_mut().insert(id);
        });
    }
    if !had_existing_image && let Some(path) = image_path.as_ref() {
        PIN_PENDING_IMAGES.with(|images| {
            images.borrow_mut().insert(id, path.clone());
        });
    }
    let task = cx.spawn(async move |cx| {
        let opened = cx
            .update(|cx| {
                gpui_kit::open_window(options, cx, move |window, cx| {
                    let handle = window.window_handle();
                    PIN_PENDING_WINDOWS.with(|windows| {
                        windows.borrow_mut().insert(id, handle);
                    });
                    if let Err(error) = apply_window_style(&*window, WindowStyle::PIN) {
                        log_error!("pin", "failed to style pin window: {error}");
                    }
                    if native_shadow {
                        enable_native_shadow(&*window);
                    } else {
                        disable_native_shadow(&*window);
                    }
                    hide_native_border(&*window);
                    crate::ui::align_client_to_bounds(&*window, bounds);
                    if click_through && let Err(error) = set_click_through(&*window, true) {
                        crate::logging::log_warn!("pin", "failed to enable click-through: {error}");
                    }
                    let view = cx.new(|cx| {
                        PinView::new(
                            id,
                            content_for_view,
                            display_id,
                            view_values,
                            initial_ocr_path,
                            defer_ocr,
                            cx,
                        )
                    });
                    view.update(cx, |view, cx| {
                        view.watch_close(window, cx);
                        view.observe_appearance(window, cx);
                        view.fit_display_to_size(
                            window.scale_factor(),
                            f32::from(bounds.size.width),
                            f32::from(bounds.size.height),
                            cx,
                        );
                    });
                    window.defer(cx, move |window, _| {
                        crate::ui::align_client_to_bounds(window, bounds)
                    });
                    view
                })
            })
            .await;
        match opened {
            Ok((window, entity)) => {
                log_info!(
                    "pin",
                    "opened pin={id} window={} at={:.0},{:.0} size={:.0}x{:.0} zoom={:.2}",
                    window.window_id().as_u64(),
                    f32::from(bounds.origin.x),
                    f32::from(bounds.origin.y),
                    f32::from(bounds.size.width),
                    f32::from(bounds.size.height),
                    zoom
                );
                cx.update(|cx| {
                    let export_padding = PIN_PENDING_PADDING
                        .with(|pending| pending.borrow_mut().remove(&id))
                        .unwrap_or(0);
                    let edit_state =
                        PIN_PENDING_EDIT_STATE.with(|pending| pending.borrow_mut().remove(&id));
                    PIN_PENDING_WINDOWS.with(|windows| {
                        windows.borrow_mut().remove(&id);
                    });
                    PIN_PENDING_IMAGES.with(|images| {
                        images.borrow_mut().remove(&id);
                    });
                    PIN_PENDING_HASHES.with(|pending| {
                        pending.borrow_mut().remove(&id);
                    });
                    let view_for_release = entity.clone();
                    let state = PinState {
                        kind,
                        entity,
                        window,
                        image_path,
                        content_hash,
                        bounds,
                        values,
                        native_shadow,
                        display: display_id,
                        edit_state,
                        export_padding,
                    };
                    PINS.with(|pins| {
                        pins.borrow_mut().insert(id, state);
                    });
                    view_for_release.update(cx, |view, _| view.release_frame_if_persisted());
                    if persist {
                        refresh_clipboard_signatures(cx);
                        save_manifest();
                    } else {
                        PIN_PENDING_RESTORE.with(|pending| {
                            pending.borrow_mut().remove(&id);
                        });
                        finish_restore_open();
                    }
                });
            }
            Err(error) => {
                log_error!("pin", "failed to open pin window: {error}");
                PIN_PENDING_WINDOWS.with(|windows| {
                    windows.borrow_mut().remove(&id);
                });
                PIN_PENDING_IMAGES.with(|images| {
                    images.borrow_mut().remove(&id);
                });
                PIN_PENDING_HASHES.with(|pending| {
                    pending.borrow_mut().remove(&id);
                });
                PIN_PENDING_PADDING.with(|pending| {
                    pending.borrow_mut().remove(&id);
                });
                PIN_PENDING_EDIT_STATE.with(|pending| {
                    pending.borrow_mut().remove(&id);
                });
                if !had_existing_image && let Some(path) = cleanup_path {
                    let _ = std::fs::remove_file(path);
                }
                if !persist {
                    PIN_PENDING_RESTORE.with(|pending| {
                        pending.borrow_mut().remove(&id);
                    });
                    cx.update(|_| finish_restore_open());
                }
            }
        }
        PIN_OPEN_TASKS.with(|tasks| {
            tasks.borrow_mut().remove(&id);
        });
    });
    PIN_OPEN_TASKS.with(|tasks| {
        tasks.borrow_mut().insert(id, task);
    });
    Some(id)
}

pub(crate) fn replace_image_with_edit_state(
    id: u64,
    frame: RgbaFrame,
    edit_state: PinEditState,
    cx: &mut App,
) -> bool {
    replace_image_inner(id, frame, Some(edit_state), cx)
}

fn replace_image_inner(
    id: u64,
    frame: RgbaFrame,
    edit_state: Option<PinEditState>,
    cx: &mut App,
) -> bool {
    let hash = crate::capture_history::hash_frame(&frame);
    let state = PINS.with(|pins| {
        let pins = pins.borrow();
        let state = pins.get(&id)?;
        let zoom = state.values.borrow().zoom;
        Some((
            state.entity.clone(),
            state.window,
            state.image_path.clone(),
            zoom,
            state.display,
        ))
    });
    let Some((entity, window_handle, image_path, zoom, display_id)) = state else {
        return false;
    };
    let Ok((window_bounds, scale)) =
        window_handle.update(cx, |_, window, _| (window.bounds(), window.scale_factor()))
    else {
        return false;
    };
    let display = display_id
        .and_then(|id| cx.displays().into_iter().find(|display| display.id() == id))
        .map(|display| display.bounds())
        .or_else(|| cx.primary_display().map(|display| display.bounds()));
    let fit = pin_display::fit_zoom_limit(
        frame.width(),
        frame.height(),
        display.map_or(0.0, |bounds| f32::from(bounds.size.width)),
        display.map_or(0.0, |bounds| f32::from(bounds.size.height)),
        scale,
    );
    let zoom = zoom.clamp(pin_display::pin_zoom_floor(fit, scale), fit);
    let width = frame.width() as f32 * zoom;
    let height = frame.height() as f32 * zoom;
    let center_x = f32::from(window_bounds.origin.x) + f32::from(window_bounds.size.width) / 2.0;
    let center_y = f32::from(window_bounds.origin.y) + f32::from(window_bounds.size.height) / 2.0;
    let bounds = pin_display::clamp_bounds_to_display(
        Bounds {
            origin: point(px(center_x - width / 2.0), px(center_y - height / 2.0)),
            size: size(px(width), px(height)),
        },
        display,
    );
    let path = if let Some(path) = image_path {
        if !write_pin_image(&path, &frame) {
            return false;
        }
        Some(path)
    } else {
        save_pin_image(id, &frame)
    };
    let origin_x = f32::from(bounds.origin.x).round() as i32;
    let origin_y = f32::from(bounds.origin.y).round() as i32;
    entity.update(cx, |view, cx| {
        view.values.borrow_mut().zoom = zoom;
        view.replace_image(Arc::new(frame), hash, cx);
    });
    let _ = window_handle.update(cx, |_, window, _| {
        window.resize(size(px(width), px(height)));
        let _ = platform_window::move_window_to(&*window, origin_x, origin_y);
    });
    PINS.with(|pins| {
        if let Some(state) = pins.borrow_mut().get_mut(&id) {
            state.kind = PinKind::Image;
            state.content_hash = Some(hash);
            state.image_path = path;
            state.bounds = bounds;
            state.edit_state = edit_state;
        }
    });
    save_manifest();
    true
}

pub(crate) fn close_pin(id: u64, cx: &mut App) {
    close_pin_inner(id, cx, true);
}

pub(super) fn close_pin_inner(id: u64, cx: &mut App, remove_window: bool) {
    pin_help::close(cx);
    close_pin_menu(cx);
    let pending = PIN_OPEN_TASKS.with(|tasks| tasks.borrow_mut().remove(&id));
    let was_restore = PIN_PENDING_RESTORE.with(|pending| pending.borrow_mut().remove(&id));
    let state = PINS.with(|pins| pins.borrow_mut().remove(&id));
    let Some(state) = state else {
        if pending.is_some() {
            if let Some(handle) =
                PIN_PENDING_WINDOWS.with(|windows| windows.borrow_mut().remove(&id))
            {
                let _ = handle.update(cx, |_, window, _| window.remove_window());
            }
            if let Some(path) = PIN_PENDING_IMAGES.with(|images| images.borrow_mut().remove(&id)) {
                let _ = std::fs::remove_file(path);
            }
            PIN_PENDING_HASHES.with(|pending| {
                pending.borrow_mut().remove(&id);
            });
            PIN_PENDING_PADDING.with(|pending| {
                pending.borrow_mut().remove(&id);
            });
            PIN_PENDING_EDIT_STATE.with(|pending| {
                pending.borrow_mut().remove(&id);
            });
            if was_restore {
                finish_restore_open();
            }
            log_info!("pin", "cancelled pending pin={id}");
        } else {
            log_warn!("pin", "close requested for missing pin={id}");
        }
        return;
    };
    PIN_PENDING_WINDOWS.with(|windows| {
        windows.borrow_mut().remove(&id);
    });
    PIN_PENDING_IMAGES.with(|images| {
        images.borrow_mut().remove(&id);
    });
    PIN_PENDING_HASHES.with(|pending| {
        pending.borrow_mut().remove(&id);
    });
    PIN_PENDING_PADDING.with(|pending| {
        pending.borrow_mut().remove(&id);
    });
    PIN_PENDING_EDIT_STATE.with(|pending| {
        pending.borrow_mut().remove(&id);
    });
    log_info!("pin", "closed pin={id} remove_window={remove_window}");
    state.entity.update(cx, |view, cx| view.release_image(cx));
    if remove_window {
        let _ = state
            .window
            .update(cx, |_, window, _| window.remove_window());
    }
    save_manifest();
    if let Some(path) = state.image_path {
        let _ = std::fs::remove_file(path);
    }
    crate::windows::schedule_memory_trim();
}

pub(super) fn persist_rotated_image(
    id: u64,
    frame: &RgbaFrame,
    hash: u64,
    bounds: Bounds<Pixels>,
) -> bool {
    let path = PINS.with(|pins| {
        pins.borrow()
            .get(&id)
            .and_then(|state| state.image_path.clone())
    });
    let saved = match path {
        Some(path) => {
            if !write_pin_image(&path, frame) {
                return false;
            }
            Some(path)
        }
        None => save_pin_image(id, frame),
    };
    if saved.is_none() {
        return false;
    }
    PINS.with(|pins| {
        if let Some(state) = pins.borrow_mut().get_mut(&id) {
            state.kind = PinKind::Image;
            state.content_hash = Some(hash);
            state.image_path = saved;
            state.bounds = bounds;
        }
    });
    save_manifest();
    true
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) fn flush_manifest() {
    save_manifest();
}

pub(crate) fn is_pin_window(handle: &AnyWindowHandle) -> bool {
    PINS.with(|pins| {
        pins.borrow()
            .values()
            .any(|state| state.window.window_id() == handle.window_id())
    })
}

pub(crate) fn refresh_recognition(cx: &mut App) {
    let entities: Vec<Entity<PinView>> = PINS.with(|pins| {
        pins.borrow()
            .values()
            .map(|state| state.entity.clone())
            .collect()
    });
    for entity in entities {
        entity.update(cx, |view, cx| {
            if view.ocr_deferred {
                return;
            }
            view.ocr = None;
            view.selection = None;
            view.selecting = false;
            view.content_generation = view.content_generation.wrapping_add(1);
            view.start_ocr(cx);
            cx.notify();
        });
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) fn click_through_count() -> usize {
    PINS.with(|pins| {
        pins.borrow()
            .values()
            .filter(|state| state.values.borrow().click_through)
            .count()
    })
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) fn release_click_through(cx: &mut App) -> usize {
    let states: Vec<(u64, Entity<PinView>, AnyWindowHandle)> = PINS.with(|pins| {
        pins.borrow()
            .iter()
            .filter(|(_, state)| state.values.borrow().click_through)
            .map(|(id, state)| (*id, state.entity.clone(), state.window))
            .collect()
    });
    let count = states.len();
    if count > 0 {
        log_info!("pin", "click-through released pins={count} reason=tray");
    }
    for (id, entity, window) in states {
        let _ = window.update(cx, |_, window, _| {
            let _ = set_click_through(&*window, false);
        });
        entity.update(cx, |_, cx| cx.notify());
        PINS.with(|pins| {
            if let Some(state) = pins.borrow_mut().get_mut(&id) {
                state.values.borrow_mut().click_through = false;
            }
        });
    }
    save_manifest();
    crate::tray::refresh_menu();
    count
}

pub(super) fn update_bounds(id: u64, bounds: Bounds<Pixels>, display: Option<DisplayId>) -> bool {
    let changed = PINS.with(|pins| {
        let mut pins = pins.borrow_mut();
        let Some(state) = pins.get_mut(&id) else {
            return false;
        };
        let changed = state.bounds != bounds || (display.is_some() && state.display != display);
        if state.bounds != bounds {
            state.bounds = bounds;
        }
        if let Some(display) = display {
            state.display = Some(display);
        }
        changed
    });
    if changed {
        save_manifest();
    }
    changed
}

pub(super) fn update_bounds_without_save(
    id: u64,
    bounds: Bounds<Pixels>,
    display: Option<DisplayId>,
) {
    PINS.with(|pins| {
        if let Some(state) = pins.borrow_mut().get_mut(&id) {
            state.bounds = bounds;
            if let Some(display) = display {
                state.display = Some(display);
            }
        }
    });
}

pub(super) fn schedule_manifest_save(cx: &mut Context<PinView>) {
    let revision = MANIFEST_REVISION.with(|revision| {
        let next = revision.get().wrapping_add(1);
        revision.set(next);
        next
    });
    cx.spawn(async move |this, cx| {
        cx.background_executor()
            .timer(Duration::from_millis(250))
            .await;
        let _ = this.update(cx, |_, _| {
            if MANIFEST_REVISION.with(|current| current.get()) == revision {
                save_manifest();
            }
        });
    })
    .detach();
}

pub(super) fn set_state_click_through(id: u64, enabled: bool) {
    PINS.with(|pins| {
        if let Some(state) = pins.borrow_mut().get_mut(&id) {
            state.values.borrow_mut().click_through = enabled;
        }
    });
    save_manifest();
}

pub(super) fn next_pin_id() -> u64 {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or_default();
    let mut id = millis.max(1);
    loop {
        let in_use = PINS.with(|pins| pins.borrow().contains_key(&id))
            || PIN_OPEN_TASKS.with(|tasks| tasks.borrow().contains_key(&id));
        if !in_use {
            return id;
        }
        id += 1;
    }
}

pub(super) fn save_pin_image(id: u64, frame: &RgbaFrame) -> Option<PathBuf> {
    let directory = crate::paths::pins_dir()?;
    let path = directory.join(format!("pin-{id}.png"));
    write_pin_image(&path, frame).then_some(path)
}

pub(super) fn write_pin_image(path: &Path, frame: &RgbaFrame) -> bool {
    let started = Instant::now();
    let Ok(bytes) = crate::image_util::encode_png(frame) else {
        return false;
    };
    let written = crate::persist::write_atomic(path, &bytes).is_ok();
    log_debug!(
        "pin",
        "pin image write bytes={} duration_ms={} ok={written}",
        bytes.len(),
        started.elapsed().as_millis()
    );
    written
}

pub(super) fn save_manifest() {
    if RESTORE_IN_FLIGHT.with(Cell::get) {
        return;
    }
    let Some(directory) = crate::paths::pins_dir() else {
        return;
    };
    let started = Instant::now();
    let mut entries: Vec<PersistedPin> = PINS.with(|pins| {
        let mut entries: Vec<PersistedPin> = pins
            .borrow()
            .iter()
            .filter_map(|(id, state)| {
                let (kind, image, text) = match &state.kind {
                    PinKind::Image => {
                        let image = state
                            .image_path
                            .as_ref()
                            .and_then(|path| path.file_name())
                            .map(|name| name.to_string_lossy().to_string())?;
                        ("image", Some(image), None)
                    }
                    PinKind::Text(text) => ("text", None, Some(text.clone())),
                };
                let values = state.values.borrow();
                Some(PersistedPin {
                    id: *id,
                    kind: kind.to_owned(),
                    image,
                    text,
                    x: f32::from(state.bounds.origin.x),
                    y: f32::from(state.bounds.origin.y),
                    width: f32::from(state.bounds.size.width),
                    height: f32::from(state.bounds.size.height),
                    opacity: values.opacity,
                    zoom: values.zoom,
                    click_through: values.click_through,
                    shadow: state.native_shadow,
                    export_padding: state.export_padding,
                    display: state.display.map(u64::from),
                })
            })
            .collect();
        entries.sort_by_key(|entry| entry.id);
        entries
    });
    entries.extend(DEFERRED_PINS.with(|pins| pins.borrow().clone()));
    let protected: std::collections::HashSet<String> = PIN_PENDING_IMAGES.with(|images| {
        images
            .borrow()
            .values()
            .filter_map(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect()
    });
    manifest::enforce_limit(&directory, &mut entries, &protected);
    DEFERRED_PINS.with(|pins| {
        pins.borrow_mut()
            .retain(|entry| entries.iter().any(|kept| kept.id == entry.id));
    });
    let count = entries.len();
    manifest::save(&directory, entries);
    log_debug!(
        "pin",
        "manifest write entries={count} duration_ms={}",
        started.elapsed().as_millis()
    );
}

#[cfg(test)]
mod tests {
    use super::manifest::PersistedPin;
    use super::{MAX_RESTORED_PINS, plan_restore};
    use std::path::Path;

    fn text_entry(id: u64, width: f32, height: f32) -> PersistedPin {
        PersistedPin {
            id,
            kind: "text".to_owned(),
            image: None,
            text: Some(format!("pin-{id}")),
            x: 0.0,
            y: 0.0,
            width,
            height,
            opacity: 1.0,
            zoom: 1.0,
            click_through: false,
            shadow: false,
            export_padding: 0,
            display: None,
        }
    }

    #[test]
    fn restore_plan_defers_entries_over_the_memory_budget() {
        let entries = vec![
            text_entry(2, 10_000.0, 10_000.0),
            text_entry(1, 10_000.0, 10_000.0),
        ];
        let plan = plan_restore(entries, Path::new(""));
        assert_eq!(plan.ready.len(), 1);
        assert_eq!(plan.deferred.len(), 1);
        assert_eq!(plan.deferred[0].id, 1);
    }

    #[test]
    fn restore_plan_caps_the_number_of_open_pins() {
        let entries = (1..=MAX_RESTORED_PINS as u64 + 1)
            .rev()
            .map(|id| text_entry(id, 20.0, 20.0))
            .collect();
        let plan = plan_restore(entries, Path::new(""));
        assert_eq!(plan.ready.len(), MAX_RESTORED_PINS);
        assert_eq!(plan.deferred.len(), 1);
        assert_eq!(plan.deferred[0].id, 1);
    }
}
