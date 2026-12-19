# The push relay's image. Its build context is assembled by cloud-run.sh:
# tools/push-relay and the two protocol crates it reads, at their repository paths.
FROM rust:1-slim-bookworm AS build
WORKDIR /src
COPY . .
RUN cargo build --release --locked --manifest-path tools/push-relay/Cargo.toml

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/tools/push-relay/target/release/push-relay /usr/local/bin/push-relay
USER nobody
ENTRYPOINT ["push-relay"]
