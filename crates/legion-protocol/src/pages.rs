//! Negotiated v1 extension. One complete JSON envelope per exchange, in
//! consecutive UTF-8 pages when necessary. No partial command is executable.
use crate::{Command, ErrorCode, MAX_FRAME, Reply, Request, Response, VERSION, line, send};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::io::BufRead;
use uuid::Uuid;

pub const MAX_MESSAGE: usize = 1024 * 1024;
// Compact JSON already escaped control characters. Embedding it as a string
// can at most double the byte count. send() checks the actual page including metadata.
const CHUNK: usize = 8000;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Page<'a> {
    version: u16,
    request: Uuid,
    offset: usize,
    total: usize,
    chunk: std::borrow::Cow<'a, str>,
}

impl Command {
    pub fn supports_pages(&self) -> bool {
        matches!(
            self,
            Self::Usage { .. }
                | Self::Memory {
                    operation: crate::project::MemoryOp::Notebook { .. }
                        | crate::project::MemoryOp::DeleteThread { .. },
                    ..
                }
                | Self::Files { .. }
                | Self::GitChange {
                    change: crate::git::Mutation::Discard { .. },
                    confirm: None,
                    ..
                }
                | Self::Chat {
                    operation: crate::chat::ChatOp::SendProvider { .. },
                    ..
                }
        )
    }
}

/// Encode before taking ownership of a live connection. A local size error
/// therefore writes zero bytes and leaves the next operation usable.
fn encode(body: &impl Serialize, id: Uuid, enabled: bool) -> Result<Vec<u8>> {
    let mut json = serde_json::to_string(body)?;
    if json.len() <= MAX_FRAME {
        json.push('\n');
        return Ok(json.into_bytes());
    }
    ensure!(
        enabled && json.len() <= MAX_MESSAGE,
        ErrorCode::InvalidRequest
    );
    let mut wire = Vec::new();
    let mut offset = 0;
    while offset < json.len() {
        let end = json.floor_char_boundary((offset + CHUNK).min(json.len()));
        send(
            &mut wire,
            &Page {
                version: VERSION,
                request: id,
                offset,
                total: json.len(),
                chunk: (&json[offset..end]).into(),
            },
        )?;
        offset = end;
    }
    Ok(wire)
}

fn assemble(first: &[u8], reader: &mut impl BufRead) -> Result<(Uuid, Vec<u8>)> {
    let mut page: Page<'_> = serde_json::from_slice(first)?;
    let (id, total) = (page.request, page.total);
    ensure!(
        (MAX_FRAME + 1..=MAX_MESSAGE).contains(&total),
        ErrorCode::InvalidRequest
    );
    let mut json = Vec::new();
    loop {
        let size = page.chunk.len();
        let remaining = total - json.len();
        ensure!(
            page.version == VERSION
                && page.request == id
                && page.total == total
                && page.offset == json.len()
                && size <= remaining.min(CHUNK)
                && (size == remaining || size >= CHUNK - 3),
            ErrorCode::InvalidRequest
        );
        json.extend_from_slice(page.chunk.as_bytes());
        if json.len() == total {
            return Ok((id, json));
        }
        let next = line(reader)?.ok_or(ErrorCode::InvalidRequest)?;
        page = serde_json::from_slice(&next)?;
    }
}

impl Request {
    pub fn encode(&self) -> Result<Vec<u8>> {
        ensure!(
            !self.pages || self.command.supports_pages(),
            ErrorCode::InvalidRequest
        );
        encode(self, self.request, self.pages)
    }

    pub fn decode(first: &[u8], reader: &mut impl BufRead, negotiated: bool) -> Result<Self> {
        let req: Self = if let Ok(req) = serde_json::from_slice(first) {
            req
        } else {
            ensure!(negotiated, ErrorCode::HelloRequired);
            let (id, json) = assemble(first, reader)?;
            let req: Self = serde_json::from_slice(&json)?;
            ensure!(req.pages && req.request == id, ErrorCode::InvalidRequest);
            req
        };
        ensure!(
            !req.pages || (negotiated && req.command.supports_pages()),
            ErrorCode::InvalidRequest
        );
        Ok(req)
    }
}

impl Response {
    pub fn encode(&self, pages: bool) -> Result<Vec<u8>> {
        let id = self.request.ok_or(ErrorCode::InvalidRequest)?;
        // A legacy client can keep the session even when the reply is too big.
        match encode(self, id, pages) {
            Err(e) if e.is::<ErrorCode>() => encode(
                &Self {
                    version: VERSION,
                    request: Some(id),
                    result: Reply::error(ErrorCode::InvalidRequest),
                },
                id,
                false,
            ),
            result => result,
        }
    }

    pub fn decode(first: &[u8], reader: &mut impl BufRead, pages: bool) -> Result<Self> {
        if let Ok(reply) = serde_json::from_slice(first) {
            return Ok(reply);
        }
        ensure!(pages, ErrorCode::InvalidRequest);
        let (id, json) = assemble(first, reader)?;
        let reply: Self = serde_json::from_slice(&json)?;
        ensure!(
            reply.request == Some(id) && reply.version == VERSION,
            ErrorCode::InvalidRequest
        );
        Ok(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::FileOp;
    use serde_json::{Value, json};

    fn save(text: String) -> Request {
        let mut req = Request::new(Command::Files {
            project: Uuid::new_v4(),
            operation: FileOp::Save {
                path: "dir/\"🐐\".txt".into(),
                revision: "a".repeat(64),
                text,
            },
        });
        req.pages = true;
        req
    }

    #[test]
    fn exact_serialized_limit_includes_envelope_and_escapes() -> Result<()> {
        let used = serde_json::to_vec(&save(String::new()))?.len();
        let mut body = "\\\"\n🐐".repeat(500);
        body.push_str(&"a".repeat(MAX_FRAME - used - (serde_json::to_vec(&body)?.len() - 2)));
        let fit = save(body.clone()).encode()?;
        assert_eq!(fit.len(), MAX_FRAME + 1);
        assert_eq!(fit.lines().count(), 1);
        body.push('z');
        let req = save(body);
        let wire = req.encode()?;
        let mut input = &wire[..];
        let first = line(&mut input)?.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&first)?["total"],
            MAX_FRAME + 1
        );
        assert!(!input.is_empty());
        let decoded = Request::decode(&first, &mut input, true)?;
        assert_eq!(serde_json::to_vec(&req)?, serde_json::to_vec(&decoded)?);
        assert!(input.is_empty());
        Ok(())
    }

    #[test]
    fn pages_reject_incomplete_reordered_or_mixed_transfers() -> Result<()> {
        let req = save("🐐\\".repeat(5000));
        let wire = req.encode()?;
        let mut input = &wire[..];
        let first = line(&mut input)?.unwrap();
        assert!(Request::decode(&first, &mut input, false).is_err());
        assert!(Request::decode(&first, &mut &b""[..], true).is_err());
        let second: Value = serde_json::from_slice(&line(&mut input)?.unwrap())?;
        for (field, value) in [
            ("version", json!(99)),
            ("request", json!(Uuid::new_v4())),
            ("offset", json!(0)),
            ("offset", json!(9000)),
            ("chunk", json!("")),
            ("total", json!(MAX_MESSAGE + 1)),
        ] {
            let mut corrupted = second.clone();
            corrupted[field] = value;
            let mut rest = Vec::new();
            send(&mut rest, &corrupted)?;
            rest.extend_from_slice(input);
            assert!(Request::decode(&first, &mut &rest[..], true).is_err());
        }
        Ok(())
    }

    #[test]
    fn bounded_legacy_reply_and_oversize_preflight() -> Result<()> {
        let mut req = save("x".repeat(MAX_FRAME));
        req.pages = false;
        assert!(req.encode().is_err());
        assert!(save("x".repeat(MAX_MESSAGE)).encode().is_err());
        let response = Response {
            version: VERSION,
            request: Some(req.request),
            result: Reply::Document {
                project: Uuid::new_v4(),
                text: "x".repeat(MAX_FRAME),
                revision: "abc".into(),
            },
        };
        let rejected: Response = serde_json::from_slice(&response.encode(false)?)?;
        assert_eq!(rejected.request, response.request);
        assert!(matches!(
            rejected.result,
            Reply::Error {
                code: ErrorCode::InvalidRequest
            }
        ));
        Ok(())
    }
}
