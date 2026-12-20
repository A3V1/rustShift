FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations
COPY examples ./examples
COPY benches ./benches
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked --bin rustshift -j 4 && cp target/release/rustshift /rustshift

FROM scratch AS binary
COPY --from=build /rustshift /rustshift
COPY LICENSE /LICENSE

FROM debian:bookworm-slim
COPY --from=binary /rustshift /usr/local/bin/rustshift
COPY LICENSE /usr/share/doc/rustshift/LICENSE
WORKDIR /workspace
USER 65532:65532
ENTRYPOINT ["rustshift"]
CMD ["--help"]
