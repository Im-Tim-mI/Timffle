//! Timffle: an incremental index of the FLV tags in a `NetStream` buffer.
//!
//! `NetStream.bufferLength`, `backBufferLength` and `NetStreamInfo` are polled
//! once per frame by players, and the stream's own tick reads `bufferLength`
//! while it waits for `bufferTime` seconds of data. Those values used to be
//! computed by parsing every tag in the buffer on every call. The index parses
//! each tag once, when it is first seen, and answers every later question from
//! the recorded tags; only the split between "played" and "ahead of the
//! playhead" is computed per call, with one binary search per tag kind.
//!
//! The results are identical to the full scan: see the tests at the bottom,
//! which compare the index with a copy of the old scan on random streams.

use super::BufferStats;
use flv_rs::{FlvReader, Tag as FlvTag, TagData as FlvTagData};
use std::io::Seek;

/// One audio, video or script tag.
#[derive(Clone, Copy, Debug)]
struct IndexedTag {
    /// Buffer offset of the tag's "previous tag size" field, i.e. where the
    /// stream parser positions itself to read this tag.
    position: usize,
    timestamp: i32,
    /// Payload bytes of this and every earlier tag of the same kind.
    cumulative: usize,
}

#[derive(Clone, Debug)]
struct KindIndex {
    /// In buffer order, positions strictly increasing.
    tags: Vec<IndexedTag>,
    /// True while the timestamps of this kind never decreased, which lets the
    /// maximum of any suffix be read off the last tag.
    monotonic: bool,
}

impl Default for KindIndex {
    fn default() -> Self {
        Self {
            tags: Vec::new(),
            monotonic: true,
        }
    }
}

impl KindIndex {
    fn push(&mut self, position: usize, timestamp: i32, payload: usize) {
        let cumulative = self.total() + payload;
        if let Some(last) = self.tags.last() {
            if timestamp < last.timestamp {
                self.monotonic = false;
            }
        }
        self.tags.push(IndexedTag {
            position,
            timestamp,
            cumulative,
        });
    }

    fn total(&self) -> usize {
        self.tags.last().map_or(0, |t| t.cumulative)
    }

    /// Payload bytes and latest timestamp of the tags at or after
    /// `play_offset`.
    fn ahead(&self, play_offset: usize) -> (usize, Option<i32>) {
        let first = self.tags.partition_point(|t| t.position < play_offset);
        let behind = if first == 0 {
            0
        } else {
            self.tags[first - 1].cumulative
        };
        let ahead = &self.tags[first..];
        let end = if ahead.is_empty() {
            None
        } else if self.monotonic {
            ahead.last().map(|t| t.timestamp)
        } else {
            ahead.iter().map(|t| t.timestamp).max()
        };
        (self.total() - behind, end)
    }
}

/// See the module documentation.
#[derive(Clone, Debug, Default)]
pub struct FlvTagIndex {
    /// Offset of the first byte no tag has been parsed from yet; `None` until
    /// the FLV header has been read.
    scanned_to: Option<usize>,
    start_ts: Option<i32>,
    end_ts: Option<i32>,
    audio: KindIndex,
    video: KindIndex,
    data: KindIndex,
}

impl FlvTagIndex {
    /// Parse the tags appended to `buffer` since the last call. `buffer` must
    /// be the same stream as before with more bytes at the end; a new source
    /// gets a new index.
    pub fn advance(&mut self, buffer: &[u8]) {
        let mut position = match self.scanned_to {
            Some(p) => p,
            None => {
                // The FLV header's DataOffset field says where the first tag
                // starts; wait until the 9-byte header is here before reading it.
                let Some(field) = buffer.get(5..9) else {
                    return;
                };
                let data_offset =
                    u32::from_be_bytes([field[0], field[1], field[2], field[3]]) as usize;
                let data_offset = if data_offset >= 9 { data_offset } else { 9 };
                self.scanned_to = Some(data_offset);
                data_offset
            }
        };
        let mut reader = FlvReader::from_parts(buffer, position);
        loop {
            let Ok(tag) = FlvTag::parse(&mut reader) else {
                break;
            };
            let end = reader.stream_position().unwrap_or(0) as usize;
            // 4 bytes previous tag size + 11 bytes tag header.
            let payload = end.saturating_sub(position).saturating_sub(15);
            if self.start_ts.is_none() {
                self.start_ts = Some(tag.timestamp);
            }
            self.end_ts = Some(self.end_ts.map_or(tag.timestamp, |t| t.max(tag.timestamp)));
            let kind = match tag.data {
                FlvTagData::Audio(_) => Some(&mut self.audio),
                FlvTagData::Video(_) => Some(&mut self.video),
                FlvTagData::Script(_) => Some(&mut self.data),
                FlvTagData::Invalid(_) => None,
            };
            if let Some(kind) = kind {
                kind.push(position, tag.timestamp, payload);
            }
            position = end;
            self.scanned_to = Some(end);
        }
    }

    /// The statistics for a playhead at buffer offset `play_offset`.
    pub fn stats(&self, play_offset: usize) -> BufferStats {
        let (audio_ahead_bytes, audio_end) = self.audio.ahead(play_offset);
        let (video_ahead_bytes, video_end) = self.video.ahead(play_offset);
        let (data_ahead_bytes, data_end) = self.data.ahead(play_offset);
        BufferStats {
            audio_bytes: self.audio.total(),
            video_bytes: self.video.total(),
            data_bytes: self.data.total(),
            audio_ahead_bytes,
            video_ahead_bytes,
            data_ahead_bytes,
            audio_end,
            video_end,
            data_end,
            start_ts: self.start_ts,
            end_ts: self.end_ts,
        }
    }

    /// Number of indexed audio + video + script tags (for diagnostics).
    #[cfg(test)]
    fn len(&self) -> usize {
        self.audio.tags.len() + self.video.tags.len() + self.data.tags.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The scan `NetStream::buffer_stats` did before the index existed, kept
    /// verbatim as the reference.
    fn reference_stats(buffer: &[u8], play_offset: usize) -> BufferStats {
        let mut stats = BufferStats::default();
        let data_offset = buffer
            .get(5..9)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .filter(|&o| o >= 9)
            .unwrap_or(9);
        let mut reader = FlvReader::from_parts(buffer, data_offset);
        loop {
            let position = reader.stream_position().unwrap_or(0) as usize;
            let Ok(tag) = FlvTag::parse(&mut reader) else {
                break;
            };
            let ahead = position >= play_offset;
            let end = reader.stream_position().unwrap_or(0) as usize;
            let payload = end.saturating_sub(position).saturating_sub(15);
            if stats.start_ts.is_none() {
                stats.start_ts = Some(tag.timestamp);
            }
            stats.end_ts = Some(stats.end_ts.map_or(tag.timestamp, |t| t.max(tag.timestamp)));
            let (total, ahead_bytes, ahead_end) = match tag.data {
                FlvTagData::Audio(_) => (
                    &mut stats.audio_bytes,
                    &mut stats.audio_ahead_bytes,
                    &mut stats.audio_end,
                ),
                FlvTagData::Video(_) => (
                    &mut stats.video_bytes,
                    &mut stats.video_ahead_bytes,
                    &mut stats.video_end,
                ),
                FlvTagData::Script(_) => (
                    &mut stats.data_bytes,
                    &mut stats.data_ahead_bytes,
                    &mut stats.data_end,
                ),
                FlvTagData::Invalid(_) => continue,
            };
            *total += payload;
            if ahead {
                *ahead_bytes += payload;
                *ahead_end = Some(ahead_end.map_or(tag.timestamp, |t| t.max(tag.timestamp)));
            }
        }
        stats
    }

    fn same(a: &BufferStats, b: &BufferStats) -> bool {
        a.audio_bytes == b.audio_bytes
            && a.video_bytes == b.video_bytes
            && a.data_bytes == b.data_bytes
            && a.audio_ahead_bytes == b.audio_ahead_bytes
            && a.video_ahead_bytes == b.video_ahead_bytes
            && a.data_ahead_bytes == b.data_ahead_bytes
            && a.audio_end == b.audio_end
            && a.video_end == b.video_end
            && a.data_end == b.data_end
            && a.start_ts == b.start_ts
            && a.end_ts == b.end_ts
    }

    /// xorshift64*, so the streams are reproducible without a crate.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    fn header(data_offset: u32) -> Vec<u8> {
        let mut v = vec![b'F', b'L', b'V', 1, 5];
        v.extend_from_slice(&data_offset.to_be_bytes());
        v.resize(data_offset as usize, 0);
        v
    }

    /// Append one tag: previous tag size, 11-byte header, `body`.
    fn tag(out: &mut Vec<u8>, tag_type: u8, timestamp: i32, body: &[u8]) {
        let prev = out.len() as u32;
        out.extend_from_slice(&prev.to_be_bytes());
        out.push(tag_type);
        let size = body.len() as u32;
        out.extend_from_slice(&size.to_be_bytes()[1..]);
        let ts = timestamp as u32;
        out.extend_from_slice(&ts.to_be_bytes()[1..]);
        out.push(ts.to_be_bytes()[0]);
        out.extend_from_slice(&[0, 0, 0]);
        out.extend_from_slice(body);
    }

    fn audio_body(rng: &mut Rng) -> Vec<u8> {
        // MP3, 44 kHz, 16-bit, stereo, then random payload.
        let mut b = vec![0x2F];
        b.resize(1 + rng.below(40) as usize, 0xAB);
        b
    }

    fn video_body(rng: &mut Rng) -> Vec<u8> {
        // Keyframe, Sorenson H.263, then random payload.
        let mut b = vec![0x12];
        b.resize(1 + rng.below(200) as usize, 0xCD);
        b
    }

    fn script_body() -> Vec<u8> {
        // Type byte only: ScriptData::parse stops at data_size.
        vec![0x02]
    }

    /// A random stream: random kinds, mostly increasing timestamps with some
    /// going backwards, some tags with corrupt bodies (audio format 12) and
    /// some of an unknown tag type.
    fn random_flv(rng: &mut Rng, tags: usize) -> (Vec<u8>, Vec<usize>) {
        let mut out = header(9 + rng.below(4) as u32 * 4);
        let mut starts = Vec::new();
        let mut ts: i32 = 0;
        for _ in 0..tags {
            starts.push(out.len());
            ts += if rng.below(10) == 0 {
                -(rng.below(50) as i32)
            } else {
                rng.below(40) as i32
            };
            match rng.below(12) {
                0..=4 => tag(&mut out, 8, ts, &audio_body(rng)),
                5..=8 => tag(&mut out, 9, ts, &video_body(rng)),
                9 => tag(&mut out, 18, ts, &script_body()),
                10 => tag(&mut out, 8, ts, &[0xC0, 1, 2, 3]),
                _ => tag(&mut out, 42, ts, &[1, 2, 3, 4, 5]),
            }
        }
        (out, starts)
    }

    fn check_all_offsets(index: &FlvTagIndex, buffer: &[u8], starts: &[usize]) {
        let mut offsets: Vec<usize> = vec![0, buffer.len(), buffer.len() + 1000];
        for &s in starts {
            offsets.extend_from_slice(&[s.saturating_sub(1), s, s + 1]);
        }
        for off in offsets {
            let a = reference_stats(buffer, off);
            let b = index.stats(off);
            assert!(
                same(&a, &b),
                "play_offset {off}: reference {a:?} != index {b:?}"
            );
        }
    }

    #[test]
    fn index_matches_full_scan_as_the_stream_arrives() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        for round in 0..40 {
            let n = 1 + rng.below(120) as usize;
            let (flv, starts) = random_flv(&mut rng, n);
            let mut index = FlvTagIndex::default();
            let mut fed = 0;
            while fed < flv.len() {
                // Chunks of random size, so tags arrive truncated in every way.
                fed = (fed + 1 + rng.below(90) as usize).min(flv.len());
                index.advance(&flv[..fed]);
                check_all_offsets(&index, &flv[..fed], &starts);
            }
            assert!(
                same(&index.stats(0), &reference_stats(&flv, 0)),
                "round {round}"
            );
        }
    }

    #[test]
    fn index_matches_full_scan_on_a_complete_stream() {
        let mut rng = Rng(42);
        for _ in 0..20 {
            let n = 1 + rng.below(400) as usize;
            let (flv, starts) = random_flv(&mut rng, n);
            let mut index = FlvTagIndex::default();
            index.advance(&flv);
            // A second advance over the same bytes must change nothing.
            let before = index.len();
            index.advance(&flv);
            assert_eq!(before, index.len());
            check_all_offsets(&index, &flv, &starts);
        }
    }

    #[test]
    fn short_or_empty_buffers() {
        for len in 0..30 {
            let (flv, _) = random_flv(&mut Rng(7), 3);
            let part = &flv[..len.min(flv.len())];
            let mut index = FlvTagIndex::default();
            index.advance(part);
            assert!(
                same(&index.stats(0), &reference_stats(part, 0)),
                "len {len}"
            );
        }
    }

    /// Timing: `cargo test --release -p ruffle_core buffer_index::tests::timing -- --ignored --nocapture`.
    /// Prints the cost of one `bufferLength`-style query on a 40,000-tag stream
    /// with the old full scan and with the index.
    #[test]
    #[ignore]
    fn timing() {
        use std::time::Instant;
        let mut rng = Rng(1);
        let (flv, _) = random_flv(&mut rng, 40_000);
        let calls = 200;
        let play_offset = flv.len() / 2;

        let t = Instant::now();
        let mut acc = 0usize;
        for _ in 0..calls {
            acc += reference_stats(&flv, play_offset).video_ahead_bytes;
        }
        let full = t.elapsed();

        let t = Instant::now();
        let mut index = FlvTagIndex::default();
        index.advance(&flv);
        let build = t.elapsed();
        let t = Instant::now();
        let mut acc2 = 0usize;
        for _ in 0..calls {
            index.advance(&flv);
            acc2 += index.stats(play_offset).video_ahead_bytes;
        }
        let indexed = t.elapsed();
        assert_eq!(acc, acc2);
        println!(
            "FLV {} bytes, {} tags: full scan {:?}/call; index build once {:?}, then {:?}/call",
            flv.len(),
            index.len(),
            full / calls,
            build,
            indexed / calls
        );
    }
}
