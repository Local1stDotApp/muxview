# syntax=docker/dockerfile:1
# Muxview web. Build from the muxview folder, because the server is built
# with the agent core beside it:
#   docker build -f web/Dockerfile -t muxview-web .

# The page: React and TypeScript, built by Vite into web/ui/dist.
FROM node:24-bookworm-slim AS page
WORKDIR /src/web/ui
COPY web/ui/package.json web/ui/package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci --no-audit --no-fund
COPY web/ui/ ./
# The apps' strings, which the page shares.
COPY spec/l10n/strings.json /src/spec/l10n/strings.json
RUN npm run build

# The server, with the page built into it.
FROM rust:1.100-bookworm AS server
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY core core
COPY web/Cargo.toml web/Cargo.toml
COPY web/src web/src
# The Feishu bridge and the apps' native library (with its binding
# generator) are members of the workspace too, so cargo reads their
# manifests; empty files stand in for their code, which the server doesn't
# build.
COPY feishu-bridge/Cargo.toml feishu-bridge/Cargo.toml
COPY ffi/Cargo.toml ffi/Cargo.toml
COPY ffi/bindgen/Cargo.toml ffi/bindgen/Cargo.toml
RUN mkdir -p feishu-bridge/src ffi/src \
    && echo 'fn main() {}' > feishu-bridge/src/main.rs \
    && touch ffi/src/lib.rs \
    && echo 'fn main() {}' > ffi/bindgen/main.rs
COPY --from=page /src/web/ui/dist web/ui/dist
# The page's files are read in when the server compiles, and the cached
# build would not notice a file that is new: touching the module that reads
# them builds the server's crate again with the page as it is now.
RUN --mount=type=cache,id=muxview-cargo-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=muxview-cargo-target,target=/src/target,sharing=locked \
    touch web/src/statics.rs \
    && CARGO_PROFILE_RELEASE_STRIP=symbols cargo build --release --locked -p muxview-web \
    && cp target/release/muxview-web /usr/local/bin/muxview-web
# The image below has no shell, so its user and folders are made here.
COPY --from=gcr.io/distroless/cc-debian12 /etc/passwd /etc/group /accounts/
RUN echo 'muxview:x:10001:10001:Muxview:/data:/sbin/nologin' >>/accounts/passwd \
    && echo 'muxview:x:10001:' >>/accounts/group \
    && mkdir -p /accounts/owned/data /accounts/plain/config

# glibc and libgcc, which the server links to, with no shell or package
# manager.
FROM gcr.io/distroless/cc-debian12
COPY --from=server /accounts/passwd /accounts/group /etc/
# Copied as entries of a folder, so /data itself takes the owner.
COPY --from=server --chown=10001:10001 /accounts/owned/ /
COPY --from=server /accounts/plain/ /
COPY --from=server /usr/local/bin/muxview-web /usr/local/bin/muxview-web
USER muxview
LABEL org.opencontainers.image.title="Muxview web" \
    org.opencontainers.image.description="Muxview web: the coding agents in your terminal multiplexer, in a browser" \
    org.opencontainers.image.source="https://github.com/Local1stDotApp/muxview" \
    org.opencontainers.image.licenses="MPL-2.0"
ENV MUXVIEW_CONFIG=/config/muxview.json \
    MUXVIEW_DATA=/data \
    MUXVIEW_BIND=0.0.0.0 \
    MUXVIEW_PORT=8080
EXPOSE 8080
VOLUME /data
ENTRYPOINT ["/usr/local/bin/muxview-web"]
