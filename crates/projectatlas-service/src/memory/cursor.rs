//! Authenticated exact-memory continuation with a fixed lifecycle evaluation instant.

use crate::ServiceResult;
use projectatlas_core::memory::{MemoryContractError, MemoryCursor, MemoryRevision};
use projectatlas_db::{AtlasStore, DbError};
use serde::{Deserialize, Serialize};

/// Absolute lifespan of an ordinary retained recovery snapshot.
const CURSOR_TTL_SECONDS: u64 = 5 * 60;
/// Fixed number of hex characters in the cursor authentication tag.
const TAG_HEX_BYTES: usize = 64;
/// Canonical lowercase digits for the opaque cursor transport.
const HEX: &[u8; 16] = b"0123456789abcdef";
/// Current private cursor encoding epoch.
const CURSOR_EPOCH: u8 = 1;

/// Signed cursor contents omit source text and raw filter values.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CursorState {
    /// Logical format of this private continuation.
    #[serde(rename = "v")]
    epoch: u8,
    /// Authored database sequence accepted on the first read.
    #[serde(rename = "s")]
    sequence: MemoryRevision,
    /// Structural generation required by the original request, if any.
    #[serde(rename = "g")]
    generation: Option<u64>,
    /// Digest of exact admitted scope, filter, output limits, and projection mode.
    #[serde(rename = "q")]
    context: String,
    /// Fixed Unix-second lifecycle instant.
    #[serde(rename = "t")]
    pub evaluated_at: u64,
    /// Absolute expiry set by the first read.
    #[serde(rename = "e")]
    expires_at: u64,
    /// Next logical row offset in the bound ordering.
    #[serde(rename = "o")]
    pub offset: u32,
}

impl CursorState {
    /// Build a new reading window or accept a previously authenticated exact snapshot.
    pub(super) fn open(
        store: &AtlasStore,
        cursor: Option<&MemoryCursor>,
        sequence: MemoryRevision,
        generation: Option<u64>,
        context: blake3::Hash,
        now: u64,
    ) -> ServiceResult<Self> {
        let context = context.to_hex().to_string();
        let Some(cursor) = cursor else {
            return Ok(Self {
                epoch: CURSOR_EPOCH,
                sequence,
                generation,
                context,
                evaluated_at: now,
                expires_at: now.checked_add(CURSOR_TTL_SECONDS).ok_or_else(invalid)?,
                offset: 0,
            });
        };
        let encoded = cursor.as_str();
        let boundary = encoded
            .len()
            .checked_sub(TAG_HEX_BYTES)
            .ok_or_else(invalid)?;
        let (body, tag) = encoded.split_at(boundary);
        let tag = blake3::Hash::from_hex(tag).map_err(|_encoding| invalid())?;
        let body = from_hex(body)?;
        if store.sign_memory_cursor(&body)? != tag {
            return Err(invalid());
        }
        let decoded: Self = serde_json::from_slice(&body).map_err(|_private_wire| invalid())?;
        if decoded.epoch != CURSOR_EPOCH || decoded.context != context {
            return Err(invalid());
        }
        if decoded.sequence != sequence
            || decoded.generation != generation
            || now >= decoded.expires_at
            || now < decoded.evaluated_at
        {
            return Err(DbError::from(MemoryContractError::StaleCursor).into());
        }
        Ok(decoded)
    }

    /// Sign a continuation without changing the window or any stored state.
    pub(super) fn continuation(
        &mut self,
        store: &AtlasStore,
        offset: u32,
    ) -> ServiceResult<MemoryCursor> {
        self.offset = offset;
        let body = serde_json::to_vec(self).map_err(|_private_wire| invalid())?;
        let tag = store.sign_memory_cursor(&body)?;
        let mut encoded = String::with_capacity(body.len() * 2 + TAG_HEX_BYTES);
        for byte in body {
            encoded.push(char::from(HEX[usize::from(byte >> 4)]));
            encoded.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
        encoded.push_str(tag.to_hex().as_str());
        MemoryCursor::try_from(encoded).map_err(|_shape| invalid())
    }
}

/// Decode canonical lowercase hex without retaining rejected cursor content.
fn from_hex(encoded: &str) -> ServiceResult<Vec<u8>> {
    let (pairs, remainder) = encoded.as_bytes().as_chunks::<2>();
    if !remainder.is_empty() || pairs.is_empty() {
        return Err(invalid());
    }
    pairs
        .iter()
        .map(|pair| {
            let part = std::str::from_utf8(pair).map_err(|_encoding| invalid())?;
            if part.bytes().any(|byte| byte.is_ascii_uppercase()) {
                return Err(invalid());
            }
            u8::from_str_radix(part, 16).map_err(|_encoding| invalid())
        })
        .collect()
}

/// Keep malformed and mismatched cursor detail out of diagnostics.
fn invalid() -> crate::ServiceError {
    DbError::from(MemoryContractError::InvalidCursor).into()
}
