//! Per-socket PCM clock shared by dictation and Emma. Keep the binding to the
//! original audio even during warmup, draining or reconnecting.
use std::collections::VecDeque;

const BYTES_PER_MS: u64 = 48; // 24 kHz mono PCM16.
const MAX_CHANGES: usize = 4096;

#[derive(Default)]
pub(super) struct Targets<T = u64> {
    target: Option<T>,
    changed: bool,
    // Bytes awaiting the gateway handshake or minimum frame size.
    pending: VecDeque<(usize, T)>,
    // Byte offsets into audio actually sent, indexed by target changes.
    changes: VecDeque<(u64, T)>,
    sent: u64,
}

impl<T: Clone + Default + Eq> Targets<T> {
    pub fn set(&mut self, target: T) {
        // The microphone callback runs independently from the UI. The first
        // nonempty drain after a focus change may contain either target.
        self.changed |= self.target.as_ref().is_some_and(|old| *old != target);
        self.target = Some(target);
    }

    pub fn capture(&mut self, bytes: usize, mut dropped: usize) {
        if bytes == 0 {
            return;
        }
        let target = if std::mem::take(&mut self.changed) {
            T::default()
        } else {
            self.target.get_or_insert_with(T::default).clone()
        };
        if let Some((count, last)) = self.pending.back_mut()
            && *last == target
        {
            *count += bytes;
        } else {
            self.pending.push_back((bytes, target));
        }
        // Trim the exact same head as the bounded PCM pre-roll.
        while dropped > 0
            && let Some((count, _)) = self.pending.front_mut()
        {
            let trim = dropped.min(*count);
            *count -= trim;
            dropped -= trim;
            if *count == 0 {
                self.pending.pop_front();
            }
        }
    }

    pub fn discard_pending(&mut self) {
        self.pending.clear();
    }

    pub fn flush(&mut self) {
        for (bytes, target) in self.pending.drain(..) {
            if self.changes.back().is_none_or(|(_, last)| *last != target) {
                self.changes.push_back((self.sent, target));
                if self.changes.len() > MAX_CHANGES {
                    self.changes.pop_front();
                }
            }
            self.sent += bytes as u64;
        }
    }

    pub fn resolve(&self, start_ms: u64, prefix_ms: u64, finishing: bool) -> T {
        // Server VAD includes prefix padding in audio_start_ms. Require a
        // single known target from that timestamp through the detection
        // millisecond. Stop adds synthetic silence outside the PCM clock.
        let start = start_ms.saturating_mul(BYTES_PER_MS);
        let end = start_ms
            .saturating_add(prefix_ms)
            .saturating_add(1)
            .saturating_mul(BYTES_PER_MS);
        if start >= self.sent || (end > self.sent && !finishing) {
            return T::default();
        }
        let i = self.changes.partition_point(|&(at, _)| at <= start);
        if i == 0 || self.changes.get(i).is_some_and(|&(at, _)| at < end) {
            return T::default();
        }
        self.changes[i - 1].1.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delayed_turns_use_original_audio_and_refuse_a_focus_boundary() {
        let mut t = Targets::default();
        t.set(14);
        t.capture(48_000, 0);
        t.flush();
        t.set(28);
        t.capture(0, 0);
        t.capture(480, 0);
        t.capture(48_000, 0);
        t.flush();
        assert_eq!(t.resolve(1100, 320, false), 28);
        assert_eq!(t.resolve(800, 320, false), 0);
        assert_eq!(t.resolve(1000, 320, false), 0);
        assert_eq!(t.resolve(100, 320, false), 14);
        assert_eq!(t.resolve(u64::MAX, 320, true), 0);
    }

    #[test]
    fn clipped_pre_roll_and_cancelled_audio_do_not_shift_later_turns() {
        let mut t = Targets::default();
        t.set(1);
        t.capture(48_000, 0);
        t.set(2);
        t.capture(480, 0);
        t.capture(48_000, 24_000);
        t.flush();
        assert_eq!(t.resolve(0, 320, false), 1);
        assert_eq!(t.resolve(510, 320, false), 2);
        t.capture(960, 0);
        t.discard_pending();
        t.set(3);
        t.capture(480, 0);
        t.capture(48_000, 0);
        t.flush();
        assert_eq!(t.resolve(1520, 320, false), 3);
        assert_eq!(t.resolve(2520, 320, true), 0);
    }

    #[test]
    fn final_partial_frames_and_draining_sockets_have_independent_clocks() {
        let mut first = Targets::default();
        first.set(11);
        first.capture(480, 0);
        assert_eq!(first.resolve(0, 320, true), 0);
        first.flush();
        let mut next = Targets::default();
        next.set(22);
        next.capture(48_000, 0);
        next.flush();
        assert_eq!(next.resolve(0, 320, false), 22);
        assert_eq!(first.resolve(0, 320, false), 0);
        assert_eq!(first.resolve(0, 320, true), 11);
        assert_eq!(first.resolve(10, 320, true), 0);
    }
}
