use std::{
    borrow::Cow,
    collections::{HashMap, VecDeque},
    future::{Future, ready},
    net::SocketAddr,
    pin::Pin,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    Json,
    extract::{ConnectInfo, Request},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::error::{ErrorDetail, ErrorResponse};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimitRule {
    pub max_requests: u32,
    pub window: Duration,
}

#[derive(Debug, Clone, Copy)]
pub struct PathRateRule {
    pub pattern: &'static str,
    pub rule: RateLimitRule,
}

#[derive(Debug, Clone)]
pub struct RateLimitConfig {
    pub enabled: bool,
    pub default_rule: RateLimitRule,
    pub max_entries: usize,
    pub custom_rules: Vec<PathRateRule>,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            default_rule: RateLimitRule {
                max_requests: 100,
                window: Duration::from_secs(60),
            },
            max_entries: 10_000,
            custom_rules: Vec::new(),
        }
    }
}

impl RateLimitConfig {
    /// Default per-route rate limits for HTTP endpoints.
    pub fn api_defaults() -> Self {
        Self {
            enabled: true,
            default_rule: RateLimitRule {
                max_requests: 100,
                window: Duration::from_secs(60),
            },
            max_entries: 10_000,
            custom_rules: vec![
                PathRateRule {
                    pattern: "/api/auth/forgot-password",
                    rule: RateLimitRule {
                        max_requests: 3,
                        window: Duration::from_secs(60),
                    },
                },
                PathRateRule {
                    pattern: "/api/auth/register",
                    rule: RateLimitRule {
                        max_requests: 5,
                        window: Duration::from_secs(60),
                    },
                },
                PathRateRule {
                    pattern: "/api/auth/reset-password",
                    rule: RateLimitRule {
                        max_requests: 5,
                        window: Duration::from_secs(60),
                    },
                },
                PathRateRule {
                    pattern: "/api/auth/login",
                    rule: RateLimitRule {
                        max_requests: 10,
                        window: Duration::from_secs(60),
                    },
                },
                PathRateRule {
                    pattern: "/api/auth/*",
                    rule: RateLimitRule {
                        max_requests: 25,
                        window: Duration::from_secs(60),
                    },
                },
            ],
        }
    }

    pub fn resolve_rule(&self, path: &str) -> (&'static str, RateLimitRule) {
        for entry in &self.custom_rules {
            if matches_pattern(entry.pattern, path) {
                return (entry.pattern, entry.rule);
            }
        }
        ("*", self.default_rule)
    }
}

fn matches_pattern(pattern: &str, path: &str) -> bool {
    if let Some(prefix) = pattern.strip_suffix("/*") {
        path.strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    } else {
        path == pattern
    }
}

pub type RateLimitOutcome = Result<(u32, Duration), Duration>;
pub type RateLimitCheckFuture<'a> = Pin<Box<dyn Future<Output = RateLimitOutcome> + Send + 'a>>;

/// Pluggable backend storage for rate-limit counters (in-memory today, Redis/Valkey later).
pub trait RateLimitStore: Send + Sync {
    fn check<'a>(
        &'a self,
        client_ip: &'a str,
        scope: &'static str,
        rule: RateLimitRule,
    ) -> RateLimitCheckFuture<'a>;
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct BucketKey {
    client_ip: Arc<str>,
    scope: &'static str,
}

struct Bucket {
    count: u32,
    reset_at: Instant,
}

struct LimiterState {
    buckets: HashMap<BucketKey, Bucket>,
    order: VecDeque<BucketKey>,
}

pub struct MemoryRateLimitStore {
    state: Mutex<LimiterState>,
    max_entries: usize,
}

impl MemoryRateLimitStore {
    pub fn new(max_entries: usize) -> Self {
        Self {
            state: Mutex::new(LimiterState {
                buckets: HashMap::new(),
                order: VecDeque::new(),
            }),
            max_entries: max_entries.max(1),
        }
    }

    pub fn check_sync(
        &self,
        client_ip: &str,
        scope: &'static str,
        rule: RateLimitRule,
    ) -> RateLimitOutcome {
        let mut guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let now = Instant::now();
        let key = BucketKey {
            client_ip: Arc::from(client_ip),
            scope,
        };

        let LimiterState { buckets, order } = &mut *guard;

        if !buckets.contains_key(&key) {
            while let Some(front) = order.front() {
                if buckets.get(front).is_none_or(|b| b.reset_at <= now) {
                    if let Some(expired_key) = order.pop_front() {
                        buckets.remove(&expired_key);
                    }
                } else {
                    break;
                }
            }
            while buckets.len() >= self.max_entries {
                let Some(oldest) = order.pop_front() else {
                    buckets.clear();
                    break;
                };
                buckets.remove(&oldest);
            }

            order.push_back(key.clone());
            buckets.insert(
                key.clone(),
                Bucket {
                    count: 0,
                    reset_at: now + rule.window,
                },
            );
        }

        let Some(bucket) = buckets.get_mut(&key) else {
            return Err(Duration::from_secs(1));
        };

        if now >= bucket.reset_at {
            bucket.count = 0;
            bucket.reset_at = now + rule.window;
        }

        let time_remaining = bucket.reset_at.saturating_duration_since(now);

        if bucket.count >= rule.max_requests {
            Err(time_remaining)
        } else {
            bucket.count += 1;
            let remaining = rule.max_requests.saturating_sub(bucket.count);
            Ok((remaining, time_remaining))
        }
    }
}

impl RateLimitStore for MemoryRateLimitStore {
    fn check<'a>(
        &'a self,
        client_ip: &'a str,
        scope: &'static str,
        rule: RateLimitRule,
    ) -> RateLimitCheckFuture<'a> {
        Box::pin(ready(self.check_sync(client_ip, scope, rule)))
    }
}

#[derive(Clone)]
pub struct RateLimiter {
    store: Arc<dyn RateLimitStore>,
    config: RateLimitConfig,
}

impl RateLimiter {
    pub fn new(config: RateLimitConfig) -> Self {
        let store = Arc::new(MemoryRateLimitStore::new(config.max_entries));
        Self::with_store(config, store)
    }

    pub fn with_store(config: RateLimitConfig, store: Arc<dyn RateLimitStore>) -> Self {
        Self { store, config }
    }

    pub fn resolve_rule(&self, path: &str) -> (&'static str, RateLimitRule) {
        self.config.resolve_rule(path)
    }

    pub async fn check_rule(
        &self,
        client_ip: &str,
        scope: &'static str,
        rule: RateLimitRule,
    ) -> RateLimitOutcome {
        if !self.config.enabled {
            return Ok((rule.max_requests, rule.window));
        }

        self.store.check(client_ip, scope, rule).await
    }
}

pub fn extract_header_ip(headers: &HeaderMap) -> Option<&str> {
    headers
        .get("cf-connecting-ip")
        .or_else(|| headers.get("x-real-ip"))
        .or_else(|| headers.get("x-forwarded-for"))
        .and_then(|val| val.to_str().ok())
        .and_then(|val| val.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

pub fn extract_client_ip(req: &Request) -> Cow<'_, str> {
    if let Some(ip) = extract_header_ip(req.headers()) {
        return Cow::Borrowed(ip);
    }

    req.extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(addr)| Cow::Owned(addr.ip().to_string()))
        .unwrap_or(Cow::Borrowed("127.0.0.1"))
}

pub async fn rate_limit_middleware(limiter: RateLimiter, req: Request, next: Next) -> Response {
    let (scope, rule) = limiter.resolve_rule(req.uri().path());
    let outcome = {
        let client_ip = extract_client_ip(&req);
        limiter.check_rule(&client_ip, scope, rule).await
    };

    match outcome {
        Ok((remaining, reset_in)) => {
            let mut response = next.run(req).await;
            let headers = response.headers_mut();

            if let Ok(limit_val) = HeaderValue::from_str(&rule.max_requests.to_string()) {
                headers.insert("x-ratelimit-limit", limit_val);
            }
            if let Ok(remaining_val) = HeaderValue::from_str(&remaining.to_string()) {
                headers.insert("x-ratelimit-remaining", remaining_val);
            }
            if let Ok(reset_val) = HeaderValue::from_str(&reset_in.as_secs().to_string()) {
                headers.insert("x-ratelimit-reset", reset_val);
            }

            response
        }
        Err(retry_after) => {
            let retry_secs = retry_after.as_secs().max(1);
            let body = Json(ErrorResponse {
                status: false,
                error: ErrorDetail {
                    code: "TOO_MANY_REQUESTS".into(),
                    message: format!(
                        "Too many requests. Please wait {} seconds before retrying.",
                        retry_secs
                    ),
                    errors: None,
                },
            });

            let mut response = (StatusCode::TOO_MANY_REQUESTS, body).into_response();
            let headers = response.headers_mut();
            if let Ok(header_val) = HeaderValue::from_str(&retry_secs.to_string()) {
                headers.insert(header::RETRY_AFTER, header_val.clone());
                headers.insert("x-retry-after", header_val);
            }
            if let Ok(limit_val) = HeaderValue::from_str(&rule.max_requests.to_string()) {
                headers.insert("x-ratelimit-limit", limit_val);
            }
            headers.insert("x-ratelimit-remaining", HeaderValue::from_static("0"));

            response
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;

    #[test]
    fn custom_rules_match_exact_before_wildcard() {
        let cfg = RateLimitConfig::api_defaults();
        assert_eq!(
            cfg.resolve_rule("/api/auth/forgot-password").1.max_requests,
            3
        );
        assert_eq!(
            cfg.resolve_rule("/api/auth/verify-email").1.max_requests,
            25
        );
        assert_eq!(cfg.resolve_rule("/api/other").1.max_requests, 100);
    }

    #[test]
    fn bucket_store_stays_strictly_bounded() -> Result<(), Box<dyn std::error::Error>> {
        let store = MemoryRateLimitStore::new(5);
        let rule = RateLimitConfig::default().default_rule;

        for i in 0..50 {
            let ip = format!("203.0.113.{i}");
            let _ = store.check_sync(&ip, "*", rule);
        }

        let guard = store
            .state
            .lock()
            .map_err(|_| "rate limiter mutex poisoned")?;
        assert!(guard.buckets.len() <= 5);
        assert!(guard.order.len() <= 5);
        Ok(())
    }

    #[test]
    fn prefers_x_real_ip_over_forwarded_for() -> Result<(), Box<dyn std::error::Error>> {
        let req = Request::builder()
            .uri("/api/auth/login")
            .header("x-forwarded-for", "1.1.1.1")
            .header("x-real-ip", "198.51.100.77")
            .body(Body::empty())?;

        assert_eq!(extract_client_ip(&req), "198.51.100.77");
        Ok(())
    }
}
