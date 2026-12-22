//! Index the current quota windows once. The original JSONL format remains
//! readable, including after a restart or a partial write.

use std::collections::{HashMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Seek, SeekFrom, Write};
use std::path::Path;

use chrono::{DateTime, FixedOffset, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use roomleft_core::forecast::{outlook, Outlook};
use roomleft_core::{ProviderId, Reading, Snapshot};

const CURRENT: &str = "history.jsonl";
const PREVIOUS: &str = "history.previous.jsonl";
const SEGMENT_BYTES: u64 = 8 * 1024 * 1024;
const HEARTBEAT: TimeDelta = TimeDelta::minutes(30);
// A 32-day limit at the fastest automatic interval needs 23,040 samples.
const MAX_SAMPLES: usize = 24_000;
const MAX_CHART_POINTS: usize = 1_024;

#[derive(Serialize)]
pub struct Series {
    pub limit: String,
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    pub points: Vec<Point>,
    /// Where the limit is heading, from every recorded point. None when there
    /// is too little to go on.
    pub outlook: Option<Outlook>,
}

#[derive(Clone, Copy, Serialize)]
pub struct Point {
    pub at: DateTime<Utc>,
    pub left: f64,
}

#[derive(Serialize, Deserialize)]
struct HistoryLine {
    at: DateTime<Utc>,
    provider: ProviderId,
    limit: String,
    used: f64,
    resets_at: Option<DateTime<Utc>>,
}

struct Track {
    limit: String,
    start: Option<DateTime<Utc>>,
    end: Option<DateTime<Utc>>,
    points: VecDeque<Point>,
}

impl Track {
    fn push(&mut self, point: Point) -> bool {
        if self.start.is_some_and(|start| point.at < start)
            || self.end.is_some_and(|end| point.at > end)
            || self.points.back().is_some_and(|last| point.at <= last.at)
        {
            return false;
        }
        if self.points.len() == MAX_SAMPLES || self.start.is_none() {
            self.points.pop_front();
        }
        self.points.push_back(point);
        true
    }

    fn series(&self, now: DateTime<Utc>, offset: FixedOffset) -> Option<Series> {
        let (start, end) = (self.start?, self.end?);
        if end <= now {
            return None;
        }
        let samples: Vec<_> = self.points.iter().map(|p| (p.at, p.left)).collect();
        let outlook = outlook(&samples, start, end, now, offset);
        // Keep both endpoints and cap the number of SVG vertices even when a
        // person checks a monthly window every two minutes.
        let last = self.points.len().saturating_sub(1);
        let stride = last.div_ceil(MAX_CHART_POINTS - 1).max(1);
        let mut points: Vec<_> = self.points.iter().step_by(stride).copied().collect();
        if !last.is_multiple_of(stride) {
            points.push(self.points[last]);
        }
        Some(Series { limit: self.limit.clone(), start, end, points, outlook })
    }
}

#[derive(Default)]
pub(super) struct History {
    tracks: HashMap<ProviderId, Vec<Track>>,
    incomplete_tail: bool,
}

impl History {
    /// Match by provider, limit and reset. Never connect a new allowance to
    /// the end of an old one, even if both have the same display name.
    fn align(&mut self, id: ProviderId, reading: &Reading) -> &mut Vec<Track> {
        let tracks = self.tracks.entry(id).or_default();
        let mut previous = std::mem::take(tracks);
        for window in &reading.windows {
            let end = window.resets_at;
            let start = window
                .length_secs
                .filter(|secs| *secs > 0)
                .and_then(TimeDelta::try_seconds)
                .and_then(|span| end?.checked_sub_signed(span));
            if let Some(i) = previous
                .iter()
                .position(|t| t.limit == window.id && t.end == end && t.start == start)
            {
                tracks.push(previous.swap_remove(i));
            } else {
                tracks.push(Track {
                    limit: window.id.clone(),
                    start,
                    end,
                    points: VecDeque::new(),
                });
            }
        }
        tracks
    }

    pub(super) fn load(dir: &Path, snapshot: &Snapshot) -> Self {
        let mut history = Self::default();
        for state in &snapshot.providers {
            if let Some(reading) = &state.reading {
                history.align(state.provider, reading);
            }
        }
        if !history.tracks.is_empty() {
            let _ = history.restore(&dir.join(PREVIOUS));
            history.incomplete_tail = history.restore(&dir.join(CURRENT)).unwrap_or(false);
        }
        history
    }

    /// Return whether the last line is missing its terminating newline.
    fn restore(&mut self, path: &Path) -> io::Result<bool> {
        let mut file = File::open(path)?;
        let skip = file.metadata()?.len().saturating_sub(SEGMENT_BYTES);
        if skip > 0 {
            // Older versions had no file size limit. Skip any partial line.
            file.seek(SeekFrom::Start(skip))?;
        }
        let mut input = BufReader::new(file);
        if skip > 0 {
            input.skip_until(b'\n')?;
        }
        let mut buf = Vec::new();
        let mut incomplete = false;
        loop {
            buf.clear();
            if input.read_until(b'\n', &mut buf)? == 0 {
                return Ok(incomplete);
            }
            incomplete = buf.last() != Some(&b'\n');
            let Ok(line) = serde_json::from_slice::<HistoryLine>(&buf) else { continue };
            let Some(tracks) = self.tracks.get_mut(&line.provider) else { continue };
            if let Some(track) =
                tracks.iter_mut().find(|t| t.limit == line.limit && t.end == line.resets_at)
            {
                track.push(Point { at: line.at, left: (100.0 - line.used).clamp(0.0, 100.0) });
            }
        }
    }

    pub(super) fn record(&mut self, dir: &Path, id: ProviderId, reading: &Reading) {
        let mut batch = Vec::new();
        for (window, track) in reading.windows.iter().zip(self.align(id, reading)) {
            let at = reading.observed_at;
            let left = (100.0 - window.used).clamp(0.0, 100.0);
            if track.points.back().is_some_and(|p| p.left == left && at - p.at < HEARTBEAT) {
                continue;
            }
            if !track.push(Point { at, left }) {
                continue;
            }
            let line = HistoryLine {
                at,
                provider: id,
                limit: window.id.clone(),
                used: window.used,
                resets_at: window.resets_at,
            };
            if serde_json::to_writer(&mut batch, &line).is_ok() {
                batch.push(b'\n');
            }
        }
        if !batch.is_empty() {
            // An interrupted write must not swallow the next good reading.
            if self.incomplete_tail {
                batch.insert(0, b'\n');
            }
            self.incomplete_tail = append(dir, &batch).is_err();
        }
    }

    pub(super) fn forget(&mut self, id: ProviderId) {
        self.tracks.remove(&id);
    }

    pub(super) fn series(&self, id: ProviderId, now: DateTime<Utc>) -> Vec<Series> {
        self.series_at(id, now, *chrono::Local::now().offset())
    }

    fn series_at(&self, id: ProviderId, now: DateTime<Utc>, offset: FixedOffset) -> Vec<Series> {
        self.tracks.get(&id).into_iter().flatten().filter_map(|t| t.series(now, offset)).collect()
    }
}

fn append(dir: &Path, batch: &[u8]) -> io::Result<()> {
    let path = dir.join(CURRENT);
    if fs::metadata(&path).is_ok_and(|m| m.len() + batch.len() as u64 > SEGMENT_BYTES) {
        fs::rename(&path, dir.join(PREVIOUS))?;
    }
    OpenOptions::new().create(true).append(true).open(path)?.write_all(batch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::{reading, Scratch};

    const ID: ProviderId = ProviderId::Codex;

    #[test]
    fn logs_changes_and_heartbeats_once_even_across_restart() {
        let dir = Scratch::new();
        let mut history = History::default();
        let now = Utc::now();
        let end = now + TimeDelta::days(2);
        let mut snapshot = Snapshot::default();
        for (min, used) in [(0, 12.0), (1, 12.0), (5, 20.0), (35, 20.0)] {
            let data = reading(now + TimeDelta::minutes(min), end, used);
            history.record(&dir.0, ID, &data);
            snapshot.provider_mut(ID).reading = Some(data);
        }
        let file = dir.0.join(CURRENT);
        assert_eq!(fs::read_to_string(&file).unwrap().lines().count(), 3);
        append(&dir.0, b"broken line").unwrap();
        let mut restored = History::load(&dir.0, &snapshot);
        restored.record(&dir.0, ID, &reading(now + TimeDelta::minutes(36), end, 20.0));
        assert_eq!(fs::read_to_string(&file).unwrap().lines().count(), 4);
        restored.record(&dir.0, ID, &reading(now + TimeDelta::minutes(37), end, 21.0));
        assert_eq!(History::load(&dir.0, &snapshot).series(ID, now)[0].points.len(), 4);
        fs::remove_file(file).unwrap();
        let series = restored.series(ID, now);
        assert_eq!(series[0].points.len(), 4);
        assert_eq!(series[0].points[0].left, 88.0);
        assert_eq!(series[0].points[2].left, 80.0);
        assert!(restored.series(ID, end).is_empty());
        assert!(restored.series(ProviderId::Claude, now).is_empty());
    }

    #[test]
    fn rotation_keeps_current_points_and_reset_boundaries() {
        let dir = Scratch::new();
        let now = Utc::now();
        let end = now + TimeDelta::days(2);
        let mut history = History::default();
        history.record(&dir.0, ID, &reading(now, end, 12.0));
        let path = dir.0.join(CURRENT);
        OpenOptions::new().write(true).open(&path).unwrap().set_len(SEGMENT_BYTES).unwrap();
        let updated = reading(now + TimeDelta::minutes(2), end, 14.0);
        history.record(&dir.0, ID, &updated);
        assert_eq!(fs::metadata(dir.0.join(PREVIOUS)).unwrap().len(), SEGMENT_BYTES);
        let mut snapshot = Snapshot::default();
        snapshot.provider_mut(ID).reading = Some(updated);
        let mut restored = History::load(&dir.0, &snapshot);
        assert_eq!(restored.series(ID, now)[0].points.len(), 2);
        let fresh = reading(end, end + TimeDelta::days(7), 0.0);
        restored.record(&dir.0, ID, &fresh);
        snapshot.provider_mut(ID).reading = Some(fresh);
        for cache in [restored, History::load(&dir.0, &snapshot)] {
            let series = cache.series(ID, end);
            assert_eq!(series[0].points.len(), 1);
            assert_eq!(series[0].points[0].left, 100.0);
        }
    }

    #[test]
    fn a_recorded_window_carries_its_outlook_and_a_thin_one_does_not() {
        let dir = Scratch::new();
        let mut history = History::default();
        let end = Utc::now() + TimeDelta::days(4);
        let begin = end - TimeDelta::days(7);
        // Three days recorded: 20 points a day at first, 30 in the last day.
        for (hours, used) in [(1, 0.0), (48, 30.0), (72, 60.0)] {
            history.record(&dir.0, ID, &reading(begin + TimeDelta::hours(hours), end, used));
        }
        let now = begin + TimeDelta::hours(72);
        let utc = FixedOffset::east_opt(0).unwrap();
        let series = history.series_at(ID, now, utc);
        let outlook = series[0].outlook.as_ref().unwrap();
        assert_eq!((outlook.low, outlook.high), (0.0, 0.0));
        assert_eq!(outlook.out_first, Some(now + TimeDelta::hours(32)));
        assert!(outlook.text.starts_with("At your pace it runs out between "));
        // A new window starts with no history, so it has no forecast yet.
        let next = end + TimeDelta::days(7);
        history.record(&dir.0, ID, &reading(end + TimeDelta::hours(1), next, 2.0));
        let fresh = history.series_at(ID, end + TimeDelta::hours(1), utc);
        assert_eq!(fresh[0].points.len(), 1);
        assert!(fresh[0].outlook.is_none());
    }

    #[test]
    fn long_series_have_bounded_memory_and_keep_both_chart_endpoints() {
        let start = Utc::now();
        let mut track = Track {
            limit: "monthly".into(),
            start: Some(start),
            end: Some(start + TimeDelta::days(30)),
            points: VecDeque::new(),
        };
        for i in 0..=MAX_SAMPLES {
            track.push(Point { at: start + TimeDelta::seconds(i as i64), left: 50.0 });
        }
        assert_eq!(track.points.len(), MAX_SAMPLES);
        let series = track.series(start, FixedOffset::east_opt(0).unwrap()).unwrap();
        assert!(series.points.len() <= MAX_CHART_POINTS);
        assert_eq!(series.points.first().unwrap().at, track.points.front().unwrap().at);
        assert_eq!(series.points.last().unwrap().at, track.points.back().unwrap().at);
    }
}
