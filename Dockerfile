# Build stage
FROM rust:1.94.1-bookworm AS builder

WORKDIR /app

# Install dependencies for OpenSSL
RUN apt-get update && apt-get install -y \
    pkg-config \
    libssl-dev \
    && rm -rf /var/lib/apt/lists/*

# Copy manifest files first for better caching
COPY Cargo.toml Cargo.lock ./

# Create a dummy main.rs to cache dependencies
RUN mkdir -p src && \
    echo "fn main() {}" > src/main.rs && \
    cargo build --release && \
    rm -rf src

# Copy actual source code
COPY src ./src

# Build the application
RUN touch src/main.rs && \
    cargo build --release

# Runtime stage
FROM debian:bookworm-slim

# Install CA certificates for HTTPS
RUN apt-get update && \
    apt-get install -y --no-install-recommends \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# Create non-root user
RUN useradd -m -u 1000 -s /bin/bash appuser

# Copy binary from builder
COPY --from=builder /app/target/release/o2-jaeger /usr/local/bin/o2-jaeger

# Copy default config
COPY config.toml /etc/o2-jaeger/config.toml

# Set ownership
RUN chown -R appuser:appuser /etc/o2-jaeger

# Switch to non-root user
USER appuser

# Expose port
EXPOSE 8080

# Health check
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD o2-jaeger --version || exit 1

# Set config path
ENV CONFIG_PATH=/etc/o2-jaeger/config.toml

ENTRYPOINT ["o2-jaeger"]
