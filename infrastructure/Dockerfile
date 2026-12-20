# syntax=docker/dockerfile:1

# Stage 1: build the plain TypeScript frontend with Vite.
FROM node:22-alpine AS frontend-build
WORKDIR /app/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY frontend/ ./
RUN npm run build

# Stage 2: build the Rust backend.
FROM rust:1-slim-bookworm AS backend-build
WORKDIR /app/backend
COPY backend/Cargo.toml backend/Cargo.lock ./
COPY backend/migrations ./migrations
COPY backend/src ./src
RUN cargo build --release --locked

# Stage 3: minimal runtime with the backend binary and built frontend.
FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=backend-build /app/backend/target/release/eai-toolkit-backend /app/backend
COPY --from=frontend-build /app/frontend/dist /app/frontend/dist
ENV FRONTEND_DIR=/app/frontend/dist \
    BIND_ADDR=0.0.0.0:8080 \
    DATABASE_URL=sqlite:///data/eai.db \
    RUST_LOG=info
VOLUME ["/data"]
EXPOSE 8080
CMD ["/app/backend"]
