# syntax=docker/dockerfile:1

# ---------- Stage 1: build ----------
FROM rust:1-slim-bookworm AS builder
WORKDIR /app

# Build only the dependencies first. This layer is cached until Cargo.toml or Cargo.lock change,
# so everyday code edits rebuild in a fraction of the time.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src \
 && echo "fn main() {}" > src/main.rs \
 && echo "" > src/lib.rs \
 && cargo build --release \
 && rm -rf src

# Now the real application. The SQL migrations are compiled into the binary.
COPY src ./src
COPY migrations ./migrations
RUN touch src/main.rs src/lib.rs && cargo build --release

# ---------- Stage 2: run ----------
FROM debian:bookworm-slim

RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --create-home --home-dir /app awaaz

WORKDIR /app
COPY --from=builder /app/target/release/awaaz /usr/local/bin/awaaz

# Never run as root.
USER awaaz

ENV BIND_ADDR=0.0.0.0:8090
EXPOSE 8090

HEALTHCHECK --interval=30s --timeout=5s --start-period=30s --retries=3 \
  CMD curl -fsS http://localhost:8090/health || exit 1

CMD ["awaaz"]