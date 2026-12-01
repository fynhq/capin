use super::*;

use crate::editor_state::EditorPreference;

pub(super) fn persist(preference: Option<EditorPreference>) {
    let Some(preference) = preference else {
        return;
    };
    settings_state::update(|settings| match preference {
        EditorPreference::RectStrokeWidth(width) => {
            settings.annotation_rect_stroke_width = width;
        }
        EditorPreference::ArrowStrokeWidth(width) => {
            settings.annotation_arrow_stroke_width = width;
        }
        EditorPreference::FontSize(size) => settings.annotation_font_size = size,
        EditorPreference::TextBackground(enabled) => {
            settings.annotation_text_background = enabled;
        }
        EditorPreference::TextOutline(enabled) => settings.annotation_text_outline = enabled,
        EditorPreference::TextAlignment(alignment) => {
            settings.annotation_text_alignment = alignment;
        }
        EditorPreference::ArrowHeads { start, end } => {
            settings.annotation_arrow_start = start;
            settings.annotation_arrow_end = end;
        }
        EditorPreference::ArrowPolyline(polyline) => {
            settings.annotation_arrow_polyline = polyline;
        }
        EditorPreference::CornerRadius(radius) => settings.annotation_corner_radius = radius,
        EditorPreference::HighlighterRadius(radius) => {
            settings.annotation_highlighter_radius = radius;
        }
        EditorPreference::NumberSize(size) => settings.annotation_number_size = size,
        EditorPreference::SpotlightRadius(radius) => settings.annotation_spotlight_radius = radius,
        EditorPreference::BlurRadius(radius) => settings.annotation_blur_radius = radius,
        EditorPreference::Fill { ellipse, filled } => {
            if ellipse {
                settings.annotation_ellipse_filled = filled;
            } else {
                settings.annotation_rect_filled = filled;
            }
        }
        EditorPreference::ShapeEllipse(ellipse) => settings.annotation_rect_ellipse = ellipse,
        EditorPreference::SpotlightIntensity(intensity) => {
            settings.annotation_spotlight_intensity = intensity;
        }
        EditorPreference::Color { tool, color } => {
            settings.apply_annotation_color(tool, color);
        }
    });
}

#[cfg(test)]
mod tests {
    use crate::settings_state;

    #[test]
    fn editor_options_track_the_persisted_defaults() {
        let settings = settings_state::AppSettings::default();
        let options = crate::editor_state::EditorOptions::from_settings(&settings);
        assert_eq!(options.font_size, settings.annotation_font_size);
        assert_eq!(
            options.rect_stroke_width,
            settings.annotation_rect_stroke_width
        );
        assert_eq!(
            options.spotlight_intensity,
            settings.annotation_spotlight_intensity
        );
    }
}
