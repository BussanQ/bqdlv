use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ByteRange {
    pub start: u64,
    pub end: u64,
}

impl ByteRange {
    pub const fn len(self) -> u64 {
        self.end - self.start + 1
    }
}

pub fn plan_segments(total: u64, maximum_segments: usize, minimum_size: u64) -> Vec<ByteRange> {
    if total == 0 {
        return Vec::new();
    }
    let maximum_segments = maximum_segments.max(1);
    let by_size = total.div_ceil(minimum_size.max(1)) as usize;
    let count = maximum_segments.min(by_size.max(1));
    let base = total / count as u64;
    let remainder = total % count as u64;
    let mut ranges = Vec::with_capacity(count);
    let mut start = 0;
    for index in 0..count {
        let length = base + u64::from((index as u64) < remainder);
        let end = start + length - 1;
        ranges.push(ByteRange { start, end });
        start = end + 1;
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::plan_segments;

    #[test]
    fn covers_file_without_gaps_or_overlap() {
        let segments = plan_segments(100, 8, 16);
        assert_eq!(segments.first().unwrap().start, 0);
        assert_eq!(segments.last().unwrap().end, 99);
        for pair in segments.windows(2) {
            assert_eq!(pair[0].end + 1, pair[1].start);
        }
        assert_eq!(
            segments.iter().map(|segment| segment.len()).sum::<u64>(),
            100
        );
    }

    #[test]
    fn empty_file_has_no_segments() {
        assert!(plan_segments(0, 8, 8).is_empty());
    }
}
