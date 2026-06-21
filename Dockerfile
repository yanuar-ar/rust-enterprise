# syntax=docker/dockerfile:1

# ---- Builder ----
FROM rust:1.93-slim-bookworm AS builder
WORKDIR /app

# curl + ca-certificates: utoipa-swagger-ui's build script downloads the UI bundle.
RUN apt-get update \
    && apt-get install -y --no-install-recommends curl ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# Build offline against committed .sqlx metadata (no database needed at build).
ENV SQLX_OFFLINE=true

# Cache dependencies: build a dummy target first, then the real sources.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src \
    && echo 'fn main() {}' > src/main.rs \
    && echo '' > src/lib.rs \
    && cargo build --release --bin rust-enterprise || true \
    && rm -rf src

COPY .sqlx ./.sqlx
COPY migrations ./migrations
COPY src ./src
# Touch so cargo rebuilds with the real sources.
RUN touch src/main.rs src/lib.rs && cargo build --release --bin rust-enterprise

# ---- Runtime ----
FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app

COPY --from=builder /app/target/release/rust-enterprise /usr/local/bin/rust-enterprise

# Migrations are embedded at compile time (sqlx::migrate!), so none are copied here.
ENV SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8080 \
    RUST_LOG=info
EXPOSE 8080

CMD ["rust-enterprise"]
