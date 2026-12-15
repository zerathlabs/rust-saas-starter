FROM lukemathwalker/cargo-chef:latest-rust-1-bookworm AS chef
WORKDIR /app

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
COPY --from=planner /app/recipe.json recipe.json
RUN cargo chef cook --release --recipe-path recipe.json
COPY . .
RUN cargo build --release --locked --bin server --bin worker

FROM debian:bookworm-slim AS runtime-base
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --no-create-home --shell /usr/sbin/nologin app
WORKDIR /app

FROM runtime-base AS api
COPY --from=builder --chown=app:app /app/target/release/server /usr/local/bin/server
USER app
ENV HOST=0.0.0.0
ENV PORT=8080
EXPOSE 8080
CMD ["server"]

FROM runtime-base AS worker
COPY --from=builder --chown=app:app /app/target/release/worker /usr/local/bin/worker
USER app
ENV WORKER_HEALTH_PORT=8082
EXPOSE 8082
CMD ["worker"]
