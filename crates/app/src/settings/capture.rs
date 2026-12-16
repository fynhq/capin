use super::*;

impl SettingsView {
    pub(super) fn capture_settings(&self, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let language = self.settings().language;

        div()
            .flex()
            .flex_col()
            .gap(px(layout::GROUP_GAP))
            .child(group(
                "settings-group-selection",
                theme,
                t(language, "settings.group.selection"),
                "",
                card(
                    theme,
                    vec![
                        self.toggle_row(
                            theme,
                            cx,
                            ToggleRow {
                                id: "settings-capture-cursor",
                                icon: icons::CURSOR,
                                kind: ToggleKind::CaptureCursor,
                            },
                        ),
                        self.double_click_row(theme, cx),
                        self.save_location_row(SaveTarget::Screenshots, theme, cx),
                    ],
                ),
            ))
            .child(group(
                "settings-group-window",
                theme,
                t(language, "settings.group.window"),
                "",
                card(
                    theme,
                    vec![
                        self.window_background_row(theme, cx),
                        self.window_padding_row(theme, cx),
                    ],
                ),
            ))
            .child(group(
                "settings-group-annotation",
                theme,
                t(language, "settings.group.annotation"),
                "",
                card(
                    theme,
                    vec![self.toggle_row(
                        theme,
                        cx,
                        ToggleRow {
                            id: "settings-annotation-uniform-color",
                            icon: icons::PALETTE,
                            kind: ToggleKind::AnnotationUniformColor,
                        },
                    )],
                ),
            ))
            .child(group(
                "settings-group-pin",
                theme,
                t(language, "settings.group.pin"),
                "",
                card(
                    theme,
                    vec![
                        self.toggle_row(
                            theme,
                            cx,
                            ToggleRow {
                                id: "settings-pin-text-ocr",
                                icon: icons::TEXT,
                                kind: ToggleKind::PinTextOcr,
                            },
                        ),
                        self.toggle_row(
                            theme,
                            cx,
                            ToggleRow {
                                id: "settings-pin-qr",
                                icon: icons::QR,
                                kind: ToggleKind::PinQr,
                            },
                        ),
                        self.repeat_pin_row(theme, cx),
                        self.pin_double_click_row(theme, cx),
                    ],
                ),
            ))
    }

    pub(super) fn toggle_row(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
        row: ToggleRow,
    ) -> AnyElement {
        let language = self.settings().language;
        let value = row.kind.value(&self.settings());
        let title = t(language, row.kind.title_key());
        let description = row
            .kind
            .description_key()
            .map(|key| t(language, key))
            .unwrap_or_default();
        let focus = super::control_focus(self, row.id, cx);
        let focus_for_click = focus.clone();
        let accent = theme.accent;
        a11y_row(
            row.id,
            title,
            div().child(
                row_shell()
                    .child(row_label_with_icon(theme, row.icon, title, description))
                    .child(
                        div()
                            .id(row.id)
                            .role(Role::Switch)
                            .aria_label(title)
                            .aria_toggled(if value { Toggled::True } else { Toggled::False })
                            .track_focus(&focus)
                            .focus_visible(move |style| style.shadow(crate::ui::focus_ring(accent)))
                            .active(move |style| style.opacity(0.85))
                            .on_key_down(cx.listener(move |this, event, window, cx| {
                                if super::handle_tab_key(this, event, window, cx) {
                                    return;
                                }
                                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                                    super::apply_toggle_action(this, row.kind, cx);
                                    cx.stop_propagation();
                                }
                            }))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                window.focus(&focus_for_click, cx);
                                super::apply_toggle_action(this, row.kind, cx);
                            }))
                            .child(toggle(theme, value, row.id, cx.reduce_motion())),
                    ),
            ),
        )
    }

    fn window_background_row(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let language = self.settings().language;
        let current =
            settings_actions::select_trigger_label(SelectKind::WindowBackground, &self.settings());
        a11y_row(
            "settings-row-window-background",
            t(language, "settings.window_background"),
            row_shell()
                .child(row_label_with_icon(
                    theme,
                    icons::IMAGE,
                    t(language, "settings.window_background"),
                    t(language, "settings.window_background_desc"),
                ))
                .child(self.select_trigger(
                    theme,
                    &current,
                    "settings-window-background",
                    SelectKind::WindowBackground,
                    cx,
                )),
        )
    }

    fn window_padding_row(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let language = self.settings().language;
        let current =
            settings_actions::select_trigger_label(SelectKind::WindowPadding, &self.settings());
        a11y_row(
            "settings-row-window-padding",
            t(language, "settings.window_padding"),
            row_shell()
                .child(row_label_with_icon(
                    theme,
                    icons::PADDING,
                    t(language, "settings.window_padding"),
                    "",
                ))
                .child(self.select_trigger(
                    theme,
                    &current,
                    "settings-window-padding",
                    SelectKind::WindowPadding,
                    cx,
                )),
        )
    }

    fn repeat_pin_row(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let language = self.settings().language;
        let current =
            settings_actions::select_trigger_label(SelectKind::RepeatPin, &self.settings());
        a11y_row(
            "settings-row-repeat-pin",
            t(language, "settings.repeat_pin"),
            row_shell()
                .child(row_label_with_icon(
                    theme,
                    icons::PIN,
                    t(language, "settings.repeat_pin"),
                    t(language, "settings.repeat_pin_desc"),
                ))
                .child(self.select_trigger(
                    theme,
                    &current,
                    "settings-repeat-pin",
                    SelectKind::RepeatPin,
                    cx,
                )),
        )
    }

    fn double_click_row(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let language = self.settings().language;
        let current =
            settings_actions::select_trigger_label(SelectKind::DoubleClick, &self.settings());
        a11y_row(
            "settings-row-double-click",
            t(language, "settings.double_click"),
            row_shell()
                .child(row_label_with_icon(
                    theme,
                    icons::CURSOR,
                    t(language, "settings.double_click"),
                    t(language, "settings.double_click_desc"),
                ))
                .child(self.select_trigger(
                    theme,
                    &current,
                    "settings-double-click",
                    SelectKind::DoubleClick,
                    cx,
                )),
        )
    }

    fn pin_double_click_row(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let language = self.settings().language;
        let current =
            settings_actions::select_trigger_label(SelectKind::PinDoubleClick, &self.settings());
        a11y_row(
            "settings-row-pin-double-click",
            t(language, "settings.pin_double_click"),
            row_shell()
                .child(row_label_with_icon(
                    theme,
                    icons::CURSOR,
                    t(language, "settings.pin_double_click"),
                    t(language, "settings.pin_double_click_desc"),
                ))
                .child(self.select_trigger(
                    theme,
                    &current,
                    "settings-pin-double-click",
                    SelectKind::PinDoubleClick,
                    cx,
                )),
        )
    }

    fn apply_select(&mut self, kind: SelectKind, value: u32, cx: &mut Context<Self>) {
        let outcome = settings_actions::apply_select(kind, value);
        if outcome.clear_status {
            self.status.clear();
        }
        cx.notify();
    }

    pub(super) fn select_trigger(
        &self,
        theme: &Theme,
        label: &str,
        id: &'static str,
        kind: SelectKind,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let anchor: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::new(Cell::new(None));
        let anchor_for_paint = anchor.clone();
        let probe = canvas(
            move |bounds, _, _| anchor_for_paint.set(Some(bounds)),
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
        .into_any_element();
        let hover = theme.control_hover;
        let chevron = theme.muted;
        let focus = super::control_focus(self, id, cx);
        let focus_for_click = focus.clone();
        let accent = theme.accent;
        let anchor_for_key = anchor.clone();
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label.to_owned())
            .relative()
            .w(px(160.0))
            .h(px(layout::BUTTON_HEIGHT))
            .flex_shrink_0()
            .px(px(10.0))
            .rounded(px(layout::BUTTON_RADIUS))
            .bg(theme.control)
            .border_1()
            .border_color(theme.border)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .text_size(px(layout::CONTROL_TEXT))
            .text_color(theme.text)
            .hover(move |style| style.bg(hover))
            .track_focus(&focus)
            .focus_visible(move |style| style.shadow(crate::ui::focus_ring(accent)))
            .active(move |style| style.opacity(0.9))
            .on_key_down(cx.listener(move |this, event, window, cx| {
                if super::handle_tab_key(this, event, window, cx) {
                    return;
                }
                if this.select_menu.is_some() && handle_select_key(this, event, cx) {
                    cx.stop_propagation();
                    return;
                }
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    open_select(this, kind, anchor_for_key.get(), cx);
                    cx.stop_propagation();
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&focus_for_click, cx);
                open_select(this, kind, anchor.get(), cx);
            }))
            .child(label.to_owned())
            .child(icons::icon(icons::CHEVRON_DOWN, 10.0, chevron))
            .child(probe)
    }

    pub(super) fn select_popup(
        &self,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let menu = self.select_menu?;
        let entries = settings_actions::select_options(menu.kind, &self.settings());

        let width = 160.0;
        let item_height = 26.0;
        let padding = 4.0;
        let height = entries.len() as f32 * item_height + padding * 2.0;
        let viewport = window.viewport_size();
        let viewport_width = f32::from(viewport.width);
        let viewport_height = f32::from(viewport.height);
        let x = crate::ui::popover_left(
            menu.anchor,
            width,
            viewport_width,
            crate::ui::PopoverAlign::End,
        );
        let y = crate::ui::popover_top_with_gap(menu.anchor, height, viewport_height, None, 4.0);

        let mut popup = div()
            .id("settings-select-popup")
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(width))
            .p(px(padding))
            .rounded(px(6.0))
            .bg(theme.popover)
            .shadow(vec![
                BoxShadow::new(
                    px(0.0),
                    px(0.0),
                    Hsla::from(rgba((u32::from(theme.text) & 0xFFFFFF00) | 0x1A)),
                )
                .spread_radius(px(1.0)),
                BoxShadow::new(px(0.0), px(4.0), Hsla::from(rgba(0x0000001A)))
                    .blur_radius(px(3.0))
                    .spread_radius(px(-1.0)),
                BoxShadow::new(px(0.0), px(2.0), Hsla::from(rgba(0x0000001A)))
                    .blur_radius(px(2.0))
                    .spread_radius(px(-2.0)),
            ])
            .flex()
            .flex_col()
            .occlude();
        for (index, option) in entries.into_iter().enumerate() {
            let selected_bg = theme.option_selected;
            let highlighted = menu.highlighted == index;
            let check = theme.text;
            let text = theme.text;
            let hover = theme.option_hover;
            let label = option.label;
            let selected = option.selected;
            let value = option.value;
            popup = popup.child(
                div()
                    .id(("settings-select-item", index))
                    .h(px(item_height))
                    .px(px(7.0))
                    .rounded(px(6.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.0))
                    .text_size(px(layout::CONTROL_TEXT))
                    .when(highlighted, |item| {
                        item.bg(selected_bg).text_color(theme.accent)
                    })
                    .when(!highlighted && selected, |item| {
                        item.bg(selected_bg).text_color(text)
                    })
                    .when(!highlighted && !selected, |item| {
                        item.text_color(text).hover(move |style| style.bg(hover))
                    })
                    .on_click(cx.listener(move |this, _, _window, cx| {
                        this.select_menu = None;
                        this.apply_select(menu.kind, value, cx);
                    }))
                    .child(div().flex_1().min_w(px(0.0)).child(label))
                    .child(div().w(px(12.0)).flex_shrink_0().when(selected, |slot| {
                        slot.child(icons::icon(icons::CHECK, 12.0, check))
                    })),
            );
        }
        let base_top = y;
        Some(
            crate::ui::enter_slide_fade(
                popup,
                SharedString::from(format!("settings-select-popup-{}", menu.kind as u8)),
                base_top,
                0.0,
                Duration::from_millis(50),
                cx.reduce_motion(),
            )
            .into_any_element(),
        )
    }
}

fn open_select(
    view: &mut SettingsView,
    kind: SelectKind,
    anchor: Option<Bounds<Pixels>>,
    cx: &mut Context<SettingsView>,
) {
    #[cfg(target_os = "macos")]
    {
        let entries = settings_actions::select_options(kind, &view.settings());
        let selected = entries.iter().position(|option| option.selected);
        let items: Vec<String> = entries.iter().map(|option| option.label.clone()).collect();
        let values: Vec<u32> = entries.iter().map(|option| option.value).collect();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1))
                .await;
            let Some(index) = platform_window::show_native_menu(&items, selected.unwrap_or(0))
            else {
                return;
            };
            let Some(value) = values.get(index).copied() else {
                return;
            };
            this.update(cx, |this, cx| this.apply_select(kind, value, cx))
                .ok();
        })
        .detach();
        let _ = anchor;
    }
    #[cfg(not(target_os = "macos"))]
    {
        let Some(anchor) = anchor else {
            return;
        };
        let highlighted = settings_actions::select_options(kind, &view.settings())
            .iter()
            .position(|option| option.selected)
            .unwrap_or(0);
        view.select_menu = Some(SelectMenu {
            kind,
            anchor,
            highlighted,
        });
        cx.notify();
    }
}

pub(super) fn handle_select_key(
    view: &mut SettingsView,
    event: &KeyDownEvent,
    cx: &mut Context<SettingsView>,
) -> bool {
    let Some(menu) = view.select_menu else {
        return false;
    };
    match event.keystroke.key.as_str() {
        "escape" => {
            view.select_menu = None;
            cx.notify();
            true
        }
        "up" | "down" => {
            let count = settings_actions::select_options(menu.kind, &view.settings()).len();
            if count == 0 {
                return true;
            }
            let delta = if event.keystroke.key == "up" { -1 } else { 1 };
            let next = (menu.highlighted as isize + delta)
                .clamp(0, count.saturating_sub(1) as isize) as usize;
            if let Some(menu) = view.select_menu.as_mut() {
                menu.highlighted = next;
            }
            cx.notify();
            true
        }
        "enter" => {
            let entries = settings_actions::select_options(menu.kind, &view.settings());
            if let Some(option) = entries.get(menu.highlighted) {
                let value = option.value;
                view.select_menu = None;
                view.apply_select(menu.kind, value, cx);
            }
            true
        }
        _ => false,
    }
}
