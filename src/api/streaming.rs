use anyhow::Result;
use futures::Stream;
use std::pin::Pin;
use std::task::{Context, Poll};

pub struct StreamParser;

impl StreamParser {
    pub fn parse_sse_lines(
        lines: impl Iterator<Item = String>,
    ) -> impl Iterator<Item = Result<String>> {
        lines.filter_map(|line| {
            if line.starts_with("data: ") {
                let data = line.strip_prefix("data: ").unwrap();
                if data == "[DONE]" {
                    None
                } else {
                    Some(Ok(data.to_string()))
                }
            } else {
                None
            }
        })
    }
}

struct SseStream {
    lines: Vec<String>,
    index: usize,
}

impl Stream for SseStream {
    type Item = Result<String>;

    fn poll_next(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        if this.index < this.lines.len() {
            let line = &this.lines[this.index];
            this.index += 1;
            if line.starts_with("data: ") {
                let data = line.strip_prefix("data: ").unwrap();
                if data == "[DONE]" {
                    Poll::Ready(None)
                } else {
                    Poll::Ready(Some(Ok(data.to_string())))
                }
            } else {
                Poll::Pending
            }
        } else {
            Poll::Ready(None)
        }
    }
}

pub async fn parse_sse_stream<R: tokio::io::AsyncBufReadExt + Unpin>(
    reader: &mut R,
) -> Result<impl Stream<Item = Result<String>> + use<R>> {
    let mut lines = Vec::new();
    let mut line = String::new();
    
    loop {
        line.clear();
        let bytes_read = reader.read_line(&mut line).await?;
        if bytes_read == 0 {
            break;
        }
        lines.push(line.trim_end().to_string());
    }

    Ok(SseStream { lines, index: 0 })
}
