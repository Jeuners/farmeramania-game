# Farmeramania-Server (nur der Server, kein Client). Bauen: docker build -t farmeramania-server .
FROM rust:1-slim AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release --locked -p farm-server

FROM debian:stable-slim
RUN useradd --system --uid 10001 --home-dir /data farm && mkdir -p /data && chown farm /data
COPY --from=build /src/target/release/farm-server /usr/local/bin/farm-server
USER farm
ENV FARM_BIND=0.0.0.0:8787 FARM_DATA=/data
VOLUME /data
EXPOSE 8787
CMD ["farm-server"]
