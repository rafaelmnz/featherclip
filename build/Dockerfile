# Ubuntu 22.04 keeps the binary compatible with libc6 >= 2.35 (the package's declared minimum).
FROM ubuntu:22.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
      build-essential pkg-config curl ca-certificates git file binutils dpkg-dev \
      fontconfig fonts-dejavu-core fonts-liberation libfontconfig1 \
      libxkbcommon-x11-0 xvfb xauth desktop-file-utils \
    && rm -rf /var/lib/apt/lists/*
ENV CARGO_HOME=/cargo RUSTUP_HOME=/rustup PATH=/cargo/bin:$PATH
# The same Rust as native/rust-toolchain.toml, so builds do not download another one.
ARG RUST_VERSION=1.100.0
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain $RUST_VERSION \
    && rustup component add clippy rustfmt \
    && cargo install --locked cargo-audit cargo-deny 2>&1 | tail -2
WORKDIR /work
# Screenshot and smoke-test tooling for running the real binary under Xvfb.
RUN apt-get update && apt-get install -y --no-install-recommends x11-apps imagemagick dbus-x11 xdotool x11-utils \
    && rm -rf /var/lib/apt/lists/*
