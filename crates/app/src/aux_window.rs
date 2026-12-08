use std::sync::Mutex;
use std::time::{Duration, Instant};

use core_capture::{CaptureTarget, MonitorInfo};
use core_types::{PhysicalPoint, PhysicalRect};
use gpui_kit::*;
use platform_capture::platform_backend;

#[derive(Clone, Copy)]
struct MaterialState {
    transparency: bool,
    settings: bool,
    transient: bool,
}

static MATERIAL: Mutex<Option<(Instant, MaterialState)>> = Mutex::new(None);
const MATERIAL_TTL: Duration = Duration::from_secs(2);

fn material_state() -> MaterialState {
    let mut cached = MATERIAL.lock().unwrap_or_else(|poison| poison.into_inner());
    if let Some((at, state)) = *cached
        && at.elapsed() < MATERIAL_TTL
    {
        return state;
    }
    let transparency = platform_window::transparency_allowed();
    #[cfg(target_os = "windows")]
    let material = transparency
        && platform_window::backdrop_supported(platform_window::BackdropMaterial::Mica);
    #[cfg(target_os = "windows")]
    let (settings, transient) = (material, material);
    #[cfg(target_os = "macos")]
    let (settings, transient) = (transparency, transparency);
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let (settings, transient) = (false, false);
    let state = MaterialState {
        transparency,
        settings,
        transient,
    };
    *cached = Some((Instant::now(), state));
    state
}

pub(crate) fn transparency_allowed() -> bool {
    material_state().transparency
}

pub(crate) fn settings_background() -> WindowBackgroundAppearance {
    #[cfg(target_os = "windows")]
    {
        if settings_material_active() {
            WindowBackgroundAppearance::MicaBackdrop
        } else {
            WindowBackgroundAppearance::Opaque
        }
    }
    #[cfg(target_os = "macos")]
    {
        if settings_material_active() {
            WindowBackgroundAppearance::Blurred
        } else {
            WindowBackgroundAppearance::Opaque
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        WindowBackgroundAppearance::Opaque
    }
}

pub(crate) fn settings_material_active() -> bool {
    material_state().settings
}

pub(crate) fn transient_background() -> WindowBackgroundAppearance {
    #[cfg(target_os = "windows")]
    {
        if transient_material_active() {
            WindowBackgroundAppearance::MicaBackdrop
        } else {
            WindowBackgroundAppearance::Transparent
        }
    }
    #[cfg(target_os = "macos")]
    {
        if transient_material_active() {
            WindowBackgroundAppearance::Blurred
        } else {
            WindowBackgroundAppearance::Transparent
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        WindowBackgroundAppearance::Transparent
    }
}

pub(crate) fn transient_material_active() -> bool {
    material_state().transient
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn open_window_with<V, F>(
    cx: &mut App,
    context: &'static str,
    options: WindowOptions,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
    on_open: F,
) -> Task<()>
where
    V: Render + 'static,
    F: FnOnce(AnyWindowHandle, Entity<V>, &mut App) + 'static,
{
    cx.spawn(async move |cx| {
        let opened = cx
            .update(|cx| gpui_kit::open_window(options, cx, build))
            .await;
        match opened {
            Ok((handle, view)) => cx.update(|cx| on_open(handle, view, cx)),
            Err(error) => crate::logging::log_error!(context, "failed to open window: {error}"),
        }
    })
}

pub(crate) fn popup_options(
    app_id: &'static str,
    bounds: Bounds<Pixels>,
    display_id: Option<DisplayId>,
    focus: bool,
    kind: WindowKind,
    background: WindowBackgroundAppearance,
) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus,
        show: true,
        kind,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id,
        window_background: background,
        app_id: Some(app_id.to_owned()),
        ..Default::default()
    }
}

pub(crate) fn place_card_window(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    frame_color: Rgba,
    cx: &mut App,
) {
    crate::ui::align_client_to_bounds(&*window, bounds);
    #[cfg(target_os = "windows")]
    if transient_material_active() {
        platform_window::set_native_border_color(
            &*window,
            (frame_color.r * 255.0).round() as u8,
            (frame_color.g * 255.0).round() as u8,
            (frame_color.b * 255.0).round() as u8,
        );
    }
    #[cfg(not(target_os = "windows"))]
    let _ = frame_color;
    window.defer(cx, move |window, _| {
        crate::ui::align_client_to_bounds(window, bounds);
    });
}

#[cfg(target_os = "windows")]
pub(crate) fn update_window_drag(drag: Option<((i32, i32), (i32, i32))>, window: &mut Window) {
    if let Some((cursor, origin)) = drag
        && let Some((cursor_x, cursor_y)) = platform_window::cursor_screen_position()
    {
        let x = origin.0 + cursor_x - cursor.0;
        let y = origin.1 + cursor_y - cursor.1;
        let _ = platform_window::move_window_to(&*window, x, y);
    }
}

pub(crate) fn target_area(target: CaptureTarget) -> Option<(PhysicalRect, MonitorInfo)> {
    let monitors = platform_backend().monitors().ok()?;
    let (area, monitor_id) = match target {
        CaptureTarget::Region(region) => {
            let monitor = monitors
                .iter()
                .find(|monitor| monitor.id == region.monitor)?;
            let area = PhysicalRect::new(
                monitor.bounds.origin.x + region.rect.origin.x,
                monitor.bounds.origin.y + region.rect.origin.y,
                region.rect.size.width,
                region.rect.size.height,
            );
            (area, monitor.id)
        }
        CaptureTarget::Window(id) => {
            let window = platform_backend()
                .windows()
                .ok()?
                .into_iter()
                .find(|window| window.id == id)?;
            let center = PhysicalPoint::new(
                window.bounds.origin.x + window.bounds.size.width as i32 / 2,
                window.bounds.origin.y + window.bounds.size.height as i32 / 2,
            );
            let monitor_id = window.monitor.or_else(|| {
                monitors
                    .iter()
                    .find(|monitor| monitor.bounds.contains(center))
                    .map(|monitor| monitor.id)
            })?;
            (window.bounds, monitor_id)
        }
        CaptureTarget::Monitor(id) => {
            let monitor = monitors.iter().find(|monitor| monitor.id == id)?;
            (monitor.bounds, monitor.id)
        }
    };
    let monitor = monitors
        .into_iter()
        .find(|monitor| monitor.id == monitor_id)?;
    Some((area, monitor))
}
