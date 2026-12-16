use super::*;

impl SettingsView {
    pub(super) fn general(&self, theme: &Theme, window: &Window, cx: &mut Context<Self>) -> Div {
        #[cfg(target_os = "macos")]
        let language = self.settings().language;
        let content = card(
            theme,
            vec![
                self.language_row(theme, cx),
                self.auto_start_row(theme, cx),
                self.toggle_row(
                    theme,
                    cx,
                    ToggleRow {
                        id: "settings-hide-tray",
                        icon: icons::GENERAL,
                        kind: ToggleKind::HideTray,
                    },
                ),
                self.logs_row(theme, cx),
                self.filename_template_row(theme, window, cx),
            ],
        );
        let page = div()
            .flex()
            .flex_col()
            .gap(px(layout::GROUP_GAP))
            .child(content);
        #[cfg(target_os = "macos")]
        let page = page.child(group(
            "settings-group-permissions",
            theme,
            t(language, "settings.group.permissions"),
            "",
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(self.permissions_card(theme, cx))
                .when(
                    !(self.permission_screen && self.permission_accessibility),
                    |body| body.child(self.permission_hint(theme, cx)),
                ),
        ));
        page
    }

    #[cfg(target_os = "macos")]
    fn permission_hint(&self, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let language = self.settings().language;
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(note(theme, t(language, "settings.permission_hint"))),
            )
            .child(
                action_button(theme, t(language, "settings.permission_restart").to_owned())
                    .id("settings-permission-restart")
                    .role(Role::Button)
                    .aria_label(t(language, "settings.permission_restart"))
                    .active(|style| style.opacity(0.88))
                    .on_click(cx.listener(|_, _, _, cx| crate::tray::restart(cx))),
            )
    }

    #[cfg(target_os = "macos")]
    fn permissions_card(&self, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let language = self.settings().language;
        card(
            theme,
            vec![
                self.permission_row(
                    theme,
                    t(language, "settings.permission_screen"),
                    t(language, "settings.permission_screen_desc"),
                    self.permission_screen,
                    platform_window::PrivacyPane::ScreenCapture,
                    cx,
                ),
                self.permission_row(
                    theme,
                    t(language, "settings.permission_accessibility"),
                    t(language, "settings.permission_accessibility_desc"),
                    self.permission_accessibility,
                    platform_window::PrivacyPane::Accessibility,
                    cx,
                ),
            ],
        )
    }

    #[cfg(target_os = "macos")]
    fn permission_row(
        &self,
        theme: &Theme,
        title: &str,
        description: &str,
        granted: bool,
        pane: platform_window::PrivacyPane,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let language = self.settings().language;
        let status = t(
            language,
            if granted {
                "settings.permission_granted"
            } else {
                "settings.permission_missing"
            },
        );
        a11y_row(
            match pane {
                platform_window::PrivacyPane::ScreenCapture => "settings-row-permission-screen",
                platform_window::PrivacyPane::Accessibility => {
                    "settings-row-permission-accessibility"
                }
            },
            title.to_owned(),
            row_shell()
                .child(row_label_with_icon(
                    theme,
                    icons::SHIELD,
                    title,
                    description,
                ))
                .child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_size(px(layout::CAPTION))
                                .text_color(if granted { theme.muted } else { theme.accent })
                                .child(status),
                        )
                        .child(
                            action_button(theme, t(language, "settings.open_settings").to_owned())
                                .id(match pane {
                                    platform_window::PrivacyPane::ScreenCapture => {
                                        "settings-open-screen-permission"
                                    }
                                    platform_window::PrivacyPane::Accessibility => {
                                        "settings-open-accessibility-permission"
                                    }
                                })
                                .role(Role::Button)
                                .aria_label(t(language, "settings.open_settings"))
                                .active(|style| style.opacity(0.88))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let (screen, accessibility) =
                                        settings_actions::open_privacy_pane(pane);
                                    this.permission_screen = screen;
                                    this.permission_accessibility = accessibility;
                                    cx.notify();
                                })),
                        ),
                ),
        )
    }

    fn language_row(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let language = self.settings().language;
        let current =
            settings_actions::select_trigger_label(SelectKind::Language, &self.settings());
        a11y_row(
            "settings-row-language",
            t(language, "settings.language"),
            row_shell()
                .child(row_label_with_icon(
                    theme,
                    icons::LANGUAGE,
                    t(language, "settings.language"),
                    "",
                ))
                .child(self.select_trigger(
                    theme,
                    &current,
                    "settings-language",
                    SelectKind::Language,
                    cx,
                )),
        )
    }

    fn auto_start_row(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let language = self.settings().language;
        let value = self.settings().auto_start;
        let focus = super::control_focus(self, "settings-auto-start", cx);
        let focus_for_click = focus.clone();
        let accent = theme.accent;

        a11y_row(
            "settings-row-auto-start",
            t(language, "settings.auto_start"),
            row_shell()
                .child(row_label_with_icon(
                    theme,
                    icons::STARTUP,
                    t(language, "settings.auto_start"),
                    "",
                ))
                .child(
                    div()
                        .id("settings-auto-start")
                        .role(Role::Switch)
                        .aria_label(t(language, "settings.auto_start"))
                        .aria_toggled(if value { Toggled::True } else { Toggled::False })
                        .track_focus(&focus)
                        .focus_visible(move |style| style.shadow(crate::ui::focus_ring(accent)))
                        .active(move |style| style.opacity(0.85))
                        .on_key_down(cx.listener(|this, event, window, cx| {
                            if super::handle_tab_key(this, event, window, cx) {
                                return;
                            }
                            if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                                super::apply_toggle_action(this, ToggleKind::AutoStart, cx);
                                cx.stop_propagation();
                            }
                        }))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            window.focus(&focus_for_click, cx);
                            super::apply_toggle_action(this, ToggleKind::AutoStart, cx);
                        }))
                        .child(toggle(
                            theme,
                            value,
                            "settings-auto-start-toggle",
                            cx.reduce_motion(),
                        )),
                ),
        )
    }

    fn logs_row(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let language = self.settings().language;
        let open = action_button(theme, t(language, "settings.open_logs").to_owned())
            .id("settings-open-logs")
            .role(Role::Button)
            .aria_label(t(language, "settings.open_logs"))
            .active(|style| style.opacity(0.88))
            .on_click(cx.listener(|_, _, _, cx| {
                let directory = settings_actions::open_log_directory();
                cx.open_with_system(&directory);
            }));
        let copy = action_button(theme, t(language, "settings.copy_diagnostics").to_owned())
            .id("settings-copy-diagnostics")
            .role(Role::Button)
            .aria_label(t(language, "settings.copy_diagnostics"))
            .active(|style| style.opacity(0.88))
            .on_click(cx.listener(|this, _, _, cx| {
                let report = settings_actions::diagnostics_report(&this.settings());
                cx.write_to_clipboard(ClipboardItem::new_string(report));
                let language = this.settings().language;
                this.show_status(SettingsNotice::DiagnosticsCopied.message(language), cx);
            }));
        a11y_row(
            "settings-row-logs",
            t(language, "settings.logs"),
            row_shell()
                .child(row_label_with_icon(
                    theme,
                    icons::LOGS,
                    t(language, "settings.logs"),
                    t(language, "settings.logs_desc"),
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(open)
                        .child(copy),
                ),
        )
    }

    pub(super) fn open_project(&self, cx: &mut Context<Self>) {
        cx.open_url(PROJECT_URL);
    }
}

pub(super) struct SettingsPlacement {
    pub(super) bounds: Bounds<Pixels>,
    pub(super) display: Option<DisplayId>,
}

pub(super) fn settings_placement(cx: &App, preferred: Option<DisplayId>) -> SettingsPlacement {
    let displays = cx.displays();
    let preferred =
        preferred.and_then(|id| displays.iter().find(|display| display.id() == id).cloned());
    let display = preferred
        .or_else(|| cx.primary_display())
        .or_else(|| displays.first().cloned());
    let Some(display) = display else {
        return SettingsPlacement {
            bounds: Bounds {
                origin: point(px(80.0), px(80.0)),
                size: size(px(layout::WINDOW_WIDTH), px(layout::WINDOW_HEIGHT)),
            },
            display: None,
        };
    };
    SettingsPlacement {
        bounds: centered_settings_bounds(display.visible_bounds()),
        display: Some(display.id()),
    }
}

const SETTINGS_MARGIN: f32 = 16.0;

fn centered_settings_bounds(visible: Bounds<Pixels>) -> Bounds<Pixels> {
    let available_width = (f32::from(visible.size.width) - SETTINGS_MARGIN * 2.0).max(1.0);
    let available_height = (f32::from(visible.size.height) - SETTINGS_MARGIN * 2.0).max(1.0);
    let width = layout::WINDOW_WIDTH
        .min(available_width)
        .max(layout::MIN_WIDTH.min(available_width));
    let height = layout::WINDOW_HEIGHT
        .min(available_height)
        .max(layout::MIN_HEIGHT.min(available_height));
    let x = f32::from(visible.origin.x) + (f32::from(visible.size.width) - width) / 2.0;
    let y = f32::from(visible.origin.y) + (f32::from(visible.size.height) - height) / 2.0;
    Bounds {
        origin: point(px(x), px(y)),
        size: size(px(width), px(height)),
    }
}

#[cfg(test)]
mod tests {
    use super::centered_settings_bounds;
    use gpui_kit::{Bounds, point, px, size};

    #[test]
    fn centers_the_default_settings_size_on_the_display() {
        let bounds = centered_settings_bounds(Bounds {
            origin: point(px(0.0), px(0.0)),
            size: size(px(1920.0), px(1080.0)),
        });
        assert_eq!(f32::from(bounds.origin.x), 525.0);
        assert_eq!(f32::from(bounds.origin.y), 220.0);
        assert_eq!(f32::from(bounds.size.width), 870.0);
        assert_eq!(f32::from(bounds.size.height), 640.0);
    }

    #[test]
    fn shrinks_the_settings_window_to_fit_a_small_work_area() {
        let bounds = centered_settings_bounds(Bounds {
            origin: point(px(-1280.0), px(0.0)),
            size: size(px(1280.0), px(560.0)),
        });
        assert_eq!(f32::from(bounds.size.width), 870.0);
        assert_eq!(f32::from(bounds.size.height), 528.0);
        assert_eq!(f32::from(bounds.origin.x), -1075.0);
        assert_eq!(f32::from(bounds.origin.y), 16.0);
    }
}
