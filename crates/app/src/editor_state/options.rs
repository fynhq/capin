use core_annotate::{AnnotationStyle, TextAlignment};

use crate::settings_state::{self, AnnotationColorTool, AppSettings};

#[derive(Clone, Debug)]
pub(crate) struct EditorOptions {
    pub(crate) font_size: f32,
    pub(crate) arrow_start: bool,
    pub(crate) arrow_end: bool,
    pub(crate) arrow_polyline: bool,
    pub(crate) text_background: bool,
    pub(crate) text_outline: bool,
    pub(crate) text_alignment: TextAlignment,
    pub(crate) corner_radius: f32,
    pub(crate) highlighter_radius: f32,
    pub(crate) number_size: u32,
    pub(crate) spotlight_radius: f32,
    pub(crate) rect_stroke_width: f32,
    pub(crate) arrow_stroke_width: f32,
    pub(crate) blur_radius: u32,
    pub(crate) rect_filled: bool,
    pub(crate) ellipse_filled: bool,
    pub(crate) shape_ellipse: bool,
    pub(crate) spotlight_intensity: u8,
    pub(crate) palette: [u32; settings_state::ANNOTATION_COLOR_TOOL_COUNT],
    pub(crate) uniform_color: bool,
    pub(crate) active_color_tool: AnnotationColorTool,
}

impl EditorOptions {
    pub(crate) fn from_settings(settings: &AppSettings) -> Self {
        let active_color_tool = AnnotationColorTool::Rect;
        Self {
            font_size: settings.annotation_font_size,
            arrow_start: settings.annotation_arrow_start,
            arrow_end: settings.annotation_arrow_end,
            arrow_polyline: settings.annotation_arrow_polyline,
            text_background: settings.annotation_text_background,
            text_outline: settings.annotation_text_outline,
            text_alignment: settings.annotation_text_alignment,
            corner_radius: settings.annotation_corner_radius,
            highlighter_radius: settings.annotation_highlighter_radius,
            number_size: settings.annotation_number_size,
            spotlight_radius: settings.annotation_spotlight_radius,
            rect_stroke_width: settings.annotation_rect_stroke_width,
            arrow_stroke_width: settings.annotation_arrow_stroke_width,
            blur_radius: settings.annotation_blur_radius,
            rect_filled: settings.annotation_rect_filled,
            ellipse_filled: settings.annotation_ellipse_filled,
            shape_ellipse: settings.annotation_rect_ellipse,
            spotlight_intensity: settings.annotation_spotlight_intensity,
            palette: if settings.annotation_uniform_color {
                [settings.annotation_color; settings_state::ANNOTATION_COLOR_TOOL_COUNT]
            } else {
                settings.annotation_colors
            },
            uniform_color: settings.annotation_uniform_color,
            active_color_tool,
        }
    }

    pub(crate) fn style(&self) -> AnnotationStyle {
        AnnotationStyle {
            color: self.palette[self.active_color_tool.index()],
            stroke_width: self.rect_stroke_width,
            font_size: self.font_size,
            corner_radius: self.corner_radius,
            highlighter_radius: self.highlighter_radius,
            blur_radius: self.blur_radius,
            filled: false,
            arrow_start: self.arrow_start,
            arrow_end: self.arrow_end,
            text_background: self.text_background,
            text_outline: self.text_outline,
            text_alignment: self.text_alignment,
            spotlight_intensity: self.spotlight_intensity,
            spotlight_radius: self.spotlight_radius,
        }
    }
}

impl Default for EditorOptions {
    fn default() -> Self {
        Self::from_settings(&AppSettings::default())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum EditorPreference {
    RectStrokeWidth(f32),
    ArrowStrokeWidth(f32),
    FontSize(f32),
    TextBackground(bool),
    TextOutline(bool),
    TextAlignment(TextAlignment),
    ArrowHeads {
        start: bool,
        end: bool,
    },
    ArrowPolyline(bool),
    CornerRadius(f32),
    HighlighterRadius(f32),
    NumberSize(u32),
    SpotlightRadius(f32),
    BlurRadius(u32),
    Fill {
        ellipse: bool,
        filled: bool,
    },
    ShapeEllipse(bool),
    SpotlightIntensity(u8),
    Color {
        tool: AnnotationColorTool,
        color: u32,
    },
}
