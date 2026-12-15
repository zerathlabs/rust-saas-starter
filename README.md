# Rust SaaS Starter

Production-ready modular monolith Rust backend starter built with **Axum**, **SQLx (PostgreSQL)**, **Tokio**, and **UtOipa / Scalar**.

## Workspace Layout

```text
rust-saas-starter/
├── apps/
│   ├── server/       # HTTP API, OpenAPI/Scalar (/docs), migrate & openapi CLI
│   └── worker/       # Background job processor (SKIP LOCKED), cleanup sweep, /healthz probe
├── crates/
│   ├── common/       # Config (.env + Varlock), password/token utils, cooperative shutdown
│   ├── db/           # PgPool setup, migrations, shared background_job outbox helpers
│   ├── email/        # EmailSender trait + Log/SMTP/Resend providers + HTML templates
│   └── telemetry/    # Structured tracing + Prometheus metrics recorder
└── migrations/           # SQLx PostgreSQL migrations (auth_core + background_jobs)
```

## Key Features

- **Lean Auth & Session Lifecycle (`/api/auth/*`):** Register, Login, Logout, `/me`, Profile update, Change password, Email verification, Forgot/Reset password (revoking prior sessions), and Session listing/revocation.
- **Security Hardening:** Argon2id password hashing (concurrency-bounded), SHA-256 hashed session & verification tokens, `HttpOnly` `SameSite=Lax` cookies + Bearer token support, Fetch Metadata + Origin CSRF middleware, per-route rate limiting, and security headers.
- **Transactional Outbox (`background_job`):** Auth emails enqueue atomically in PostgreSQL inside the same transaction as user/token writes, and `worker` claims and retries them via `FOR UPDATE SKIP LOCKED` with bounded exponential backoff + stale-lock recovery.
- **Zero-Race Migrations:** Run `cargo run -p server -- migrate` as a pre-deploy step and set `RUN_MIGRATIONS=false` across API replicas.
- **Observability & Health:** `/health/live`, `/health/ready`, `/metrics` (Prometheus + `METRICS_TOKEN`), OpenAPI (`/openapi.json`, `/docs`), and worker `/healthz` (`WORKER_HEALTH_PORT=8082`).
- **Pagination Helpers:** Both offset (`PaginatedResponse<T>`) and keyset cursor (`CursorPage<T>`) helpers in `server/src/shared/pagination.rs`.

## Quickstart

```bash
cp .env.example .env
docker compose up -d postgres
cargo run -p server -- migrate
cargo run -p server
# In a second terminal:
cargo run -p worker
```

## Testing & Linting

```bash
cargo fmt --all -- --check
cargo clippy --workspace --locked --all-targets --all-features -- -D warnings
cargo test --workspace --locked --all-features

# Live PostgreSQL integration tests:
TEST_DATABASE_URL=postgres://postgres:postgres@localhost:5432/starter \
  cargo test -p server --test integration_db -- --ignored
```
