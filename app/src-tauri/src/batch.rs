//! Groups terminal output into fewer, larger events so a burst of output (a
//! big diff) doesn't flood the window with tiny messages.

use std::time::{Duration, Instant};

pub const FLUSH_EVERY: Duration = Duration::from_millis(16);
pub const FLUSH_BYTES: usize = 64 * 1024;

pub struct Batcher {
    buf: Vec<u8>,
    last_flush: Instant,
}

impl Batcher {
    pub fn new(now: Instant) -> Self {
        Batcher { buf: Vec::new(), last_flush: now }
    }

    /// Adds output; returns text when it is time to send it.
    pub fn push(&mut self, bytes: &[u8], now: Instant) -> Option<String> {
        self.buf.extend_from_slice(bytes);
        if self.buf.len() >= FLUSH_BYTES || now.duration_since(self.last_flush) >= FLUSH_EVERY {
            return self.flush(now);
        }
        None
    }

    /// Sends whatever is waiting (except an unfinished UTF-8 character).
    pub fn flush(&mut self, now: Instant) -> Option<String> {
        self.last_flush = now;
        let mut out = String::new();
        let mut rest: &[u8] = &self.buf;
        loop {
            match std::str::from_utf8(rest) {
                Ok(s) => {
                    out.push_str(s);
                    rest = &[];
                    break;
                }
                Err(e) => {
                    let (good, after) = rest.split_at(e.valid_up_to());
                    out.push_str(std::str::from_utf8(good).unwrap_or_default());
                    match e.error_len() {
                        // An unfinished character at the end: keep it for next time.
                        None => {
                            rest = after;
                            break;
                        }
                        Some(n) => {
                            out.push('\u{fffd}');
                            rest = &after[n..];
                        }
                    }
                }
            }
        }
        let keep = rest.to_vec();
        self.buf = keep;
        if out.is_empty() { None } else { Some(out) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_is_batched() {
        let t0 = Instant::now();
        let mut b = Batcher::new(t0);
        assert_eq!(b.push(b"a", t0 + Duration::from_millis(1)), None);
        assert_eq!(b.push(b"b", t0 + Duration::from_millis(5)), None);
        assert_eq!(b.push(b"c", t0 + Duration::from_millis(20)).as_deref(), Some("abc"));
        assert_eq!(b.flush(t0 + Duration::from_millis(21)), None);
    }

    #[test]
    fn utf8_split_is_kept_for_next_push() {
        let t0 = Instant::now();
        let mut b = Batcher::new(t0);
        let e = "é".as_bytes();
        assert_eq!(b.push(&[b'x', e[0]], t0 + Duration::from_millis(20)).as_deref(), Some("x"));
        assert_eq!(b.push(&[e[1]], t0 + Duration::from_millis(40)).as_deref(), Some("é"));
    }

    #[test]
    fn big_output_flushes_at_64kb() {
        let t0 = Instant::now();
        let mut b = Batcher::new(t0);
        let big = vec![b'x'; FLUSH_BYTES];
        assert_eq!(b.push(&big, t0).map(|s| s.len()), Some(FLUSH_BYTES));
    }

    #[test]
    fn invalid_bytes_become_replacement_characters() {
        let t0 = Instant::now();
        let mut b = Batcher::new(t0);
        assert_eq!(b.push(&[b'a', 0xff, b'b'], t0 + Duration::from_millis(20)).as_deref(), Some("a\u{fffd}b"));
    }
}
