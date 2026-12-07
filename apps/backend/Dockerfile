# Backend image: one static-ish binary on a minimal base (FIN-NFR-36).
# Build from apps/backend:  docker build -t runway-backend apps/backend
# The same image runs the API (default command) and the migrations (`/app/finance-backend migrate`).

FROM rust:1-bookworm AS build
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked --bin finance-backend \
    && cp target/release/finance-backend /finance-backend

# Slim Debian with CA certificates and a shell (App Platform's run_command needs one).
FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 app
COPY --from=build /finance-backend /app/finance-backend
USER app
ENV APP_ENV=production \
    PORT=4000
EXPOSE 4000
CMD ["/app/finance-backend"]
