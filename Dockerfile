FROM node:26-trixie-slim@sha256:d1bc497dd8ceb2b022365a924f667bca16d1cfe64079911ede70f426a8346818 AS scripts
WORKDIR /src
COPY package.json package-lock.json ./
RUN --mount=type=cache,target=/root/.npm,sharing=locked \
    npm ci --no-audit --no-fund

FROM rust:1.100.1-trixie@sha256:d8efef4176c256ac3b3a94cb964ce570e37906df5a818b4e8a0993a886b5932f AS chef
ENV RUSTUP_AUTO_INSTALL=0
RUN apt-get update \
    && apt-get install -y --no-install-recommends musl-tools \
    && rm -rf /var/lib/apt/lists/* \
    && rustup target add "$(uname -m)-unknown-linux-musl"
ENV CC_aarch64_unknown_linux_musl=musl-gcc CC_x86_64_unknown_linux_musl=musl-gcc
# mimalloc-sys builds without CMake, so its no_thp feature leaves huge pages on; this sets the default CMake would.
ENV CFLAGS_aarch64_unknown_linux_musl=-DMI_DEFAULT_ALLOW_THP=0 CFLAGS_x86_64_unknown_linux_musl=-DMI_DEFAULT_ALLOW_THP=0
WORKDIR /src
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    cargo install cargo-chef --locked --version 0.1.78 \
    && cargo install cargo-auditable --locked --version 0.7.8
COPY rust-toolchain.toml ./
RUN rustc --version

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS cook
COPY --from=planner /src/recipe.json recipe.json
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    cargo chef cook --release --locked --target "$(uname -m)-unknown-linux-musl" --recipe-path recipe.json --package site \
    && cargo chef cook --release --locked --target "$(uname -m)-unknown-linux-musl" --recipe-path recipe.json --package workshop --no-default-features

FROM cook AS build-site
COPY . .
COPY --from=scripts /src/node_modules node_modules
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    cargo auditable build --release --locked --target "$(uname -m)-unknown-linux-musl" -p site \
    && install -D -m 0555 "target/$(uname -m)-unknown-linux-musl/release/site" /out/site \
    && /out/site build

FROM cook AS build-workshop
COPY . .
COPY --from=scripts /src/node_modules node_modules
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    cargo run --release --locked --target "$(uname -m)-unknown-linux-musl" -p workshop -- build \
    && cargo auditable build --release --locked --target "$(uname -m)-unknown-linux-musl" -p workshop --no-default-features \
    && install -D -m 0555 "target/$(uname -m)-unknown-linux-musl/release/workshop" /out/workshop

FROM scratch AS runtime
USER 65532:65532
ENV HOST=0.0.0.0 PORT=8080
EXPOSE 8080

FROM runtime AS workshop
COPY --from=build-workshop /src/examples/workshop/forms /src/examples/workshop/forms
COPY --from=build-workshop /src/examples/workshop/build /src/examples/workshop/build
COPY --from=build-workshop /out/workshop /usr/local/bin/workshop
ENTRYPOINT ["/usr/local/bin/workshop"]
CMD ["serve"]

FROM runtime AS site
COPY --from=build-site /src/crates/surface-kit/kit /src/crates/surface-kit/kit
COPY --from=build-site /src/examples/workshop/forms /src/examples/workshop/forms
COPY --from=build-site /src/site/build /src/site/build
COPY --from=build-site /out/site /usr/local/bin/site
ENTRYPOINT ["/usr/local/bin/site"]
CMD ["serve"]
