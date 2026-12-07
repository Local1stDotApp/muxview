# syntax=docker/dockerfile:1
# Muxview web. Build from the muxview folder, because the server is built
# with the agent core beside it:
#   docker build -f web/Dockerfile -t muxview-web .

# The page: TypeScript bundled into one script, no framework.
FROM node:24-bookworm-slim AS page
WORKDIR /src/web/ui
COPY web/ui/package.json web/ui/package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci --no-audit --no-fund
COPY web/ui/ ./
# The apps' strings, which the page shares.
COPY spec/l10n/strings.json /src/spec/l10n/strings.json
RUN npm run build

# The server, with the page inside its jar.
FROM eclipse-temurin:21-jdk AS server
WORKDIR /src
COPY android/gradle/libs.versions.toml android/gradle/libs.versions.toml
COPY android/agent-core android/agent-core
COPY android/agent-ssh android/agent-ssh
COPY web/gradlew web/gradle.properties web/settings.gradle.kts web/build.gradle.kts web/
COPY web/gradle web/gradle
COPY web/src web/src
COPY --from=page /src/web/ui/dist web/ui/dist
WORKDIR /src/web
RUN --mount=type=cache,target=/root/.gradle ./gradlew --no-daemon --quiet installDist

FROM eclipse-temurin:21-jre
RUN useradd --uid 10001 --user-group --home-dir /data --no-create-home muxview \
    && mkdir -p /data /config && chown muxview:muxview /data
COPY --from=server /src/web/build/install/muxview-web /opt/muxview-web
USER muxview
ENV MUXVIEW_CONFIG=/config/muxview.json \
    MUXVIEW_DATA=/data \
    MUXVIEW_BIND=0.0.0.0 \
    MUXVIEW_PORT=8080
EXPOSE 8080
VOLUME /data
ENTRYPOINT ["/opt/muxview-web/bin/muxview-web"]
