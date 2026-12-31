FROM rust:1 as build

WORKDIR /app

COPY . .

ARG PATR_BUILD_VERSION
ARG CARGO_FLAGS=""
ENV SQLX_OFFLINE=true
RUN cargo build --release --package api --locked $CARGO_FLAGS

FROM ubuntu:noble

WORKDIR /app

RUN apt update && apt install -y libssl-dev ca-certificates dumb-init
COPY --from=build /app/target/release/api .

CMD ["dumb-init", "./api"]
