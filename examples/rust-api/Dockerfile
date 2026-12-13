FROM rust:1.100-bookworm AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY src src
COPY examples examples
COPY benches benches
RUN cargo build --release --locked --example rust-api

FROM debian:bookworm-slim
COPY --from=build /build/target/release/examples/rust-api /usr/local/bin/rust-api
CMD ["rust-api"]
