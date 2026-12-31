use std::time::Duration;

use crate::FRAME_RATE;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameTimeline {
    start: Option<Duration>,
    next_index: u64,
}

impl FrameTimeline {
    pub fn new() -> Self {
        Self {
            start: None,
            next_index: 0,
        }
    }

    pub fn submit(&mut self, timestamp: Duration) -> FrameDecision {
        let start = *self.start.get_or_insert(timestamp);
        let elapsed = timestamp.saturating_sub(start);
        let index = (elapsed.as_nanos() * u128::from(FRAME_RATE) / 1_000_000_000) as u64;

        if index < self.next_index {
            return FrameDecision::Drop;
        }

        self.next_index = index + 1;
        FrameDecision::Encode { index }
    }

    pub const fn next_index(&self) -> u64 {
        self.next_index
    }

    pub fn reset(&mut self) {
        self.start = None;
        self.next_index = 0;
    }
}

impl Default for FrameTimeline {
    fn default() -> Self {
        Self::new()
    }
}

pub const MAX_GAP_FILL_FRAMES: u64 = 30;

pub const fn gap_fill_count(previous_index: u64, index: u64) -> u64 {
    let gap = index.saturating_sub(previous_index.saturating_add(1));
    if gap > MAX_GAP_FILL_FRAMES {
        MAX_GAP_FILL_FRAMES
    } else {
        gap
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameDecision {
    Encode { index: u64 },
    Drop,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_frame_defines_index_zero() {
        let mut timeline = FrameTimeline::new();
        assert_eq!(
            timeline.submit(Duration::from_secs(5)),
            FrameDecision::Encode { index: 0 }
        );
    }

    #[test]
    fn consecutive_frames_map_to_increasing_indices() {
        let mut timeline = FrameTimeline::new();
        assert_eq!(
            timeline.submit(Duration::ZERO),
            FrameDecision::Encode { index: 0 }
        );
        assert_eq!(
            timeline.submit(Duration::from_millis(34)),
            FrameDecision::Encode { index: 1 }
        );
        assert_eq!(
            timeline.submit(Duration::from_millis(67)),
            FrameDecision::Encode { index: 2 }
        );
    }

    #[test]
    fn late_frames_are_dropped() {
        let mut timeline = FrameTimeline::new();
        timeline.submit(Duration::ZERO);
        timeline.submit(Duration::from_millis(100));
        assert_eq!(
            timeline.submit(Duration::from_millis(50)),
            FrameDecision::Drop
        );
    }

    #[test]
    fn gaps_advance_to_the_next_frame_index() {
        let mut timeline = FrameTimeline::new();
        timeline.submit(Duration::ZERO);
        assert_eq!(
            timeline.submit(Duration::from_millis(100)),
            FrameDecision::Encode { index: 3 }
        );
    }

    #[test]
    fn gap_fill_counts_skipped_indices_with_a_cap() {
        assert_eq!(gap_fill_count(0, 1), 0);
        assert_eq!(gap_fill_count(0, 2), 1);
        assert_eq!(gap_fill_count(4, 9), 4);
        assert_eq!(gap_fill_count(9, 9), 0);
        assert_eq!(
            gap_fill_count(0, MAX_GAP_FILL_FRAMES + 21),
            MAX_GAP_FILL_FRAMES
        );
        assert_eq!(gap_fill_count(u64::MAX, u64::MAX), 0);
    }

    #[test]
    fn reset_starts_a_new_timeline() {
        let mut timeline = FrameTimeline::new();
        timeline.submit(Duration::ZERO);
        timeline.submit(Duration::from_millis(500));
        timeline.reset();
        assert_eq!(
            timeline.submit(Duration::from_secs(10)),
            FrameDecision::Encode { index: 0 }
        );
    }
}
