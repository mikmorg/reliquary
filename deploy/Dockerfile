# The home server. Build from the top of the repository:
#   docker build -f deploy/Dockerfile -t reliquary .
FROM rust:1.97-slim-trixie AS build
WORKDIR /src
RUN apt-get update -qq && apt-get install -y -qq gcc >/dev/null
COPY Cargo.toml Cargo.lock ./
COPY crates crates
# the desktop app is not part of this image
RUN sed -i 's/, "crates\/client", "crates\/devbridge", "app\/src-tauri"\]/]/; /^default-members/d; /^reliquary-client/d' Cargo.toml \
 && cargo build --release -p reliquary-server --bin reliquary

FROM debian:trixie-slim
RUN apt-get update -qq && apt-get install -y -qq ca-certificates nano tzdata \
    libheif-examples libheif-plugin-libde265 libheif-plugin-dav1d >/dev/null && rm -rf /var/lib/apt/lists/* \
 && useradd --uid 8460 --home /var/lib/reliquary --shell /usr/sbin/nologin reliquary && install -d -o reliquary /var/lib/reliquary
COPY --from=build /src/target/release/reliquary /usr/local/bin/reliquary
USER reliquary
ENV RELIQUARY_DATA=/var/lib/reliquary RELIQUARY_LISTEN=0.0.0.0:8460 EDITOR=nano
VOLUME /var/lib/reliquary
EXPOSE 8460
HEALTHCHECK CMD ["bash", "-c", "</dev/tcp/127.0.0.1/8460"]
CMD ["reliquary", "serve"]
