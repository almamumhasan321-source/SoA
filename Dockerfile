# One builder, six runtimes.
#
# The workspace is compiled once, so the six services share a dependency graph
# and a build cache rather than compiling tokio six times. Each service then
# gets its own image carrying one binary and nothing else, which is why these
# images are tens of megabytes rather than hundreds: there is no runtime, no
# interpreter and no package manager in them.

FROM rust:1.90-slim AS builder
WORKDIR /src
RUN apt-get update \
 && apt-get install -y --no-install-recommends pkg-config \
 && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY services ./services
# The registry and the build directory are cache mounts, so a rebuild after a
# one-line change does not download the index again.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --workspace --locked \
 && mkdir -p /out \
 && cp target/release/order-service target/release/inventory-service \
       target/release/payment-service target/release/loyalty-service \
       target/release/notification-service target/release/feed-service /out/

# A base the six runtimes share. Distroless carries glibc and its certificates
# and nothing else: no shell, no package manager, no utilities. That is both a
# smaller image and a smaller attack surface, and it is why there is no
# healthcheck in docker-compose.yml — there is nothing in here that could make
# an HTTP request. The nonroot tag runs as uid 65532.
FROM gcr.io/distroless/cc-debian12:nonroot AS runtime
WORKDIR /app

FROM runtime AS order
COPY --from=builder /out/order-service /app/service
COPY services/order/itineraries /app/itineraries
ENV SERVICE_NAME=order-service PORT=9680
EXPOSE 9680
ENTRYPOINT ["/app/service"]

FROM runtime AS inventory
COPY --from=builder /out/inventory-service /app/service
ENV SERVICE_NAME=inventory-service PORT=9681
EXPOSE 9681
ENTRYPOINT ["/app/service"]

FROM runtime AS payment
COPY --from=builder /out/payment-service /app/service
ENV SERVICE_NAME=payment-service PORT=9682
EXPOSE 9682
ENTRYPOINT ["/app/service"]

FROM runtime AS loyalty
COPY --from=builder /out/loyalty-service /app/service
ENV SERVICE_NAME=loyalty-service PORT=9683
EXPOSE 9683
ENTRYPOINT ["/app/service"]

FROM runtime AS notification
COPY --from=builder /out/notification-service /app/service
ENV SERVICE_NAME=notification-service PORT=9684
EXPOSE 9684
ENTRYPOINT ["/app/service"]

FROM runtime AS feed
COPY --from=builder /out/feed-service /app/service
ENV SERVICE_NAME=feed-service PORT=9685
EXPOSE 9685
ENTRYPOINT ["/app/service"]
