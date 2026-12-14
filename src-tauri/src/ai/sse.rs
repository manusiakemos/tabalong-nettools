//! Minimal Server-Sent Events decoder: bytes in, `(event, data)` pairs out.
//! Chunks may split lines and UTF-8 sequences anywhere.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent {
    /// `event:` field, empty when the server sent none
    pub event: String,
    /// `data:` lines joined with `\n`
    pub data: String,
}

/// Upper bound for one buffered line, so a server that never sends a newline
/// cannot grow memory without limit.
const MAX_LINE: usize = 1024 * 1024;

#[derive(Default)]
pub struct SseDecoder {
    buf: Vec<u8>,
    event: String,
    data: Vec<String>,
}

impl SseDecoder {
    pub fn feed(&mut self, chunk: &[u8]) -> Result<Vec<SseEvent>, String> {
        self.buf.extend_from_slice(chunk);
        let mut out = Vec::new();
        while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
            let mut line: Vec<u8> = self.buf.drain(..=pos).collect();
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            let line = String::from_utf8_lossy(&line);
            self.line(&line, &mut out);
        }
        if self.buf.len() > MAX_LINE {
            return Err("the AI server sent an oversized stream line".into());
        }
        Ok(out)
    }

    /// Flushes a last event that was not followed by a blank line.
    pub fn finish(&mut self) -> Vec<SseEvent> {
        let mut out = Vec::new();
        if !self.buf.is_empty() {
            let rest = std::mem::take(&mut self.buf);
            let line = String::from_utf8_lossy(&rest).trim_end_matches('\r').to_string();
            self.line(&line, &mut out);
        }
        self.dispatch(&mut out);
        out
    }

    fn line(&mut self, line: &str, out: &mut Vec<SseEvent>) {
        if line.is_empty() {
            self.dispatch(out);
            return;
        }
        if line.starts_with(':') {
            return;
        }
        let (field, value) = match line.split_once(':') {
            Some((f, v)) => (f, v.strip_prefix(' ').unwrap_or(v)),
            None => (line, ""),
        };
        match field {
            "event" => self.event = value.to_string(),
            "data" => self.data.push(value.to_string()),
            _ => {}
        }
    }

    fn dispatch(&mut self, out: &mut Vec<SseEvent>) {
        if self.data.is_empty() {
            self.event.clear();
            return;
        }
        out.push(SseEvent {
            event: std::mem::take(&mut self.event),
            data: std::mem::take(&mut self.data).join("\n"),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_split_chunks_and_crlf() {
        let mut d = SseDecoder::default();
        let mut got = d.feed(b"event: content_block_delta\r\nda").unwrap();
        assert!(got.is_empty());
        got.extend(d.feed(b"ta: {\"a\":1}\r\n\r\n: ping\n\ndata: x\n").unwrap());
        got.extend(d.feed(b"data: y\n\n").unwrap());
        assert_eq!(
            got,
            vec![
                SseEvent {
                    event: "content_block_delta".into(),
                    data: "{\"a\":1}".into()
                },
                SseEvent {
                    event: String::new(),
                    data: "x\ny".into()
                },
            ]
        );
    }

    #[test]
    fn keeps_utf8_split_across_chunks() {
        let mut d = SseDecoder::default();
        let text = "data: halo dunia 🌏\n\n".as_bytes();
        let (a, b) = text.split_at(text.len() - 4);
        assert!(d.feed(a).unwrap().is_empty());
        assert_eq!(d.feed(b).unwrap()[0].data, "halo dunia 🌏");
    }

    #[test]
    fn finish_flushes_unterminated_event() {
        let mut d = SseDecoder::default();
        assert!(d.feed(b"data: [DONE]").unwrap().is_empty());
        assert_eq!(d.finish()[0].data, "[DONE]");
    }
}
