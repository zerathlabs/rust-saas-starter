use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

/// Generic offset pagination wrapper for list endpoints.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PaginatedResponse<T> {
    pub data: Vec<T>,
    pub page: i64,
    pub limit: i64,
    pub total: i64,
    pub total_pages: i64,
}

impl<T> PaginatedResponse<T> {
    pub const fn new(data: Vec<T>, page: i64, limit: i64, total: i64) -> Self {
        let total_pages = if limit > 0 && total > 0 {
            (total - 1) / limit + 1
        } else {
            0
        };

        Self {
            data,
            page,
            limit,
            total,
            total_pages,
        }
    }
}

/// Keyset cursor query parameters (`created_at`, `id`) for append-only feeds and audit logs.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
pub struct CursorQueryParams {
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

/// Decoded `(created_at, id)` keyset cursor for stable descending pagination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimestampCursor {
    pub created_at: DateTime<Utc>,
    pub id: Uuid,
}

impl TimestampCursor {
    pub fn encode(&self) -> Result<String, serde_json::Error> {
        let json = serde_json::to_vec(self)?;
        Ok(URL_SAFE_NO_PAD.encode(json))
    }

    pub fn decode(raw: &str) -> Option<Self> {
        let bytes = URL_SAFE_NO_PAD.decode(raw.trim()).ok()?;
        serde_json::from_slice(&bytes).ok()
    }
}

/// Generic cursor pagination wrapper; fetch `limit + 1` rows and pass them to `from_rows`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CursorPage<T> {
    pub data: Vec<T>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

impl<T> CursorPage<T> {
    pub fn from_rows(
        mut rows: Vec<T>,
        limit: usize,
        key_fn: impl FnOnce(&T) -> TimestampCursor,
    ) -> Self {
        let has_more = rows.len() > limit;
        if has_more {
            rows.truncate(limit);
        }
        let next_cursor = if has_more {
            rows.last().and_then(|item| key_fn(item).encode().ok())
        } else {
            None
        };

        Self {
            data: rows,
            next_cursor,
            has_more,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paginated_response_calculates_total_pages() {
        let p = PaginatedResponse::new(vec![1, 2, 3], 1, 2, 5);
        assert_eq!(p.total_pages, 3);

        let zero_limit = PaginatedResponse::new(Vec::<i32>::new(), 1, 0, 5);
        assert_eq!(zero_limit.total_pages, 0);
    }

    #[test]
    fn cursor_round_trips_and_truncates_extra_row() {
        let now = Utc::now();
        let id = Uuid::new_v4();
        let cursor = TimestampCursor {
            created_at: now,
            id,
        };
        let encoded = cursor.encode();
        assert!(encoded.is_ok());
        if let Ok(token) = encoded {
            assert_eq!(TimestampCursor::decode(&token), Some(cursor));
        }

        let rows = vec![1_i32, 2, 3];
        let page = CursorPage::from_rows(rows, 2, |_| cursor);
        assert_eq!(page.data, vec![1, 2]);
        assert!(page.has_more);
        assert!(page.next_cursor.is_some());
    }
}
