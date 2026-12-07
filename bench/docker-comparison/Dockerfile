# SPDX-License-Identifier: Apache-2.0
# The image the benchmark runs in. With the Docker socket mounted, both Nautra
# and `docker run` are timed from inside the same Linux VM.
ARG NAUTRA_IMAGE=ghcr.io/aid-on/nautra:0.3.0
FROM ${NAUTRA_IMAGE} AS nautra
FROM alpine:3.22
RUN apk add --no-cache hyperfine docker-cli curl python3
COPY --from=nautra /usr/local/bin/nautra /usr/local/bin/nautra
COPY out/ /w/
