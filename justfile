default:
    @just --list

infra:        # start PostgreSQL container
    docker compose up -d postgres

up:           # start Postgres, migrate, API server, and worker via Docker
    docker compose up --build

down:         # stop Docker Compose services
    docker compose down

migrate:      # run pending PostgreSQL migrations
    cargo run -p server -- migrate

server:       # run the HTTP API server locally
    cargo run -p server

worker:       # run the background worker locally
    cargo run -p worker

openapi:      # print OpenAPI JSON specification to stdout (no DB required)
    cargo run -q -p server -- openapi

fmt:          # format all Rust crates
    cargo fmt --all

test:         # unit + router smoke tests (no database required)
    cargo test --workspace --locked --all-features

test-db:      # run live PostgreSQL integration tests (requires TEST_DATABASE_URL)
    cargo test -p server --locked --test integration_db -- --ignored

check:        # exact CI verification gate
    cargo fmt --all -- --check
    cargo clippy --workspace --locked --all-targets --all-features -- -D warnings
    cargo test --workspace --locked --all-features
