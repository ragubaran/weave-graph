#!/usr/bin/env bash
# Installs the prebuilt `llama-completion` binary (+ its shared libs) that
# `weave ask --generate` shells out to, for macOS/Linux. No checksum file
# is published upstream for these archives (verified against the GitHub
# API at authoring time) -- by default this is a convenience path verified
# only by TLS, not by content hash. Set LLAMA_CPP_SHA256 to a digest you
# trust (e.g. one you computed yourself from a prior verified download) to
# have this script check the archive against it before installing,
# matching `weave slm pull --sha256`'s checksum-or-refuse discipline.
set -euo pipefail

BIN_NAME="llama-completion"
DEST_DIR="${WEAVE_LLM_DIR:-$HOME/.cache/weave/runtime}"

if command -v "$BIN_NAME" >/dev/null 2>&1; then
    echo "llama-completion already on PATH: $(command -v "$BIN_NAME")"
    exit 0
fi
if [ -x "$DEST_DIR/$BIN_NAME" ]; then
    echo "llama-completion already installed: $DEST_DIR/$BIN_NAME"
    echo "export WEAVE_LLM_BIN=\"$DEST_DIR/$BIN_NAME\""
    exit 0
fi

OS="$(uname -s)"
ARCH="$(uname -m)"
case "$OS-$ARCH" in
    Linux-x86_64) ASSET="ubuntu-x64" ;;
    Linux-aarch64 | Linux-arm64) ASSET="ubuntu-arm64" ;;
    Darwin-arm64) ASSET="macos-arm64" ;;
    *)
        echo "WARNING: no prebuilt llama-completion archive for $OS/$ARCH." >&2
        echo "  Known supported: Linux x86_64, Linux arm64, macOS arm64 (Apple Silicon)." >&2
        echo "  No musl-Linux or Intel-macOS build is published upstream either." >&2
        echo "  Build from source instead -- see docs/product/slm-feature.md." >&2
        exit 1
        ;;
esac

FALLBACK_TAG="b13718"
if [ -n "${LLAMA_CPP_TAG:-}" ]; then
    TAG="$LLAMA_CPP_TAG"
else
    # curl's output is captured in full before grep -m1 runs, not piped
    # directly -- grep closing the pipe early on a live curl|grep pipe
    # trips a SIGPIPE/CURLE_WRITE_ERROR that `pipefail` then propagates.
    API_RESPONSE="$(curl -fsSL "https://api.github.com/repos/ggml-org/llama.cpp/releases?per_page=1" 2>/dev/null || true)"
    TAG="$(printf '%s' "$API_RESPONSE" | grep -m1 '"tag_name"' | sed -E 's/.*"tag_name": *"([^"]+)".*/\1/' || true)"
    if [ -z "$TAG" ]; then
        echo "WARNING: could not resolve the latest llama.cpp release tag from the GitHub API." >&2
        echo "  Falling back to a known-good pinned tag: $FALLBACK_TAG" >&2
        TAG="$FALLBACK_TAG"
    fi
fi

URL="https://github.com/ggml-org/llama.cpp/releases/download/${TAG}/llama-${TAG}-bin-${ASSET}.tar.gz"

if [ -n "${LLAMA_CPP_SHA256:-}" ]; then
    echo "LLAMA_CPP_SHA256 set -- archive will be checksum-verified before install."
else
    echo "WARNING: upstream llama.cpp publishes no checksum file for this archive."
    echo "  This download is verified by TLS only, not by a content hash."
    echo "  Set LLAMA_CPP_SHA256=<digest> to verify against a hash you trust,"
    echo "  or build from source instead: see docs/product/slm-feature.md."
fi
echo
echo "Fetching $URL ..."

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

if ! curl -fL --retry 3 -o "$TMP/archive.tar.gz" "$URL"; then
    echo "ERROR: download failed -- $URL may not exist for tag $TAG." >&2
    echo "  Check https://github.com/ggml-org/llama.cpp/releases for the current tag" >&2
    echo "  and retry with: LLAMA_CPP_TAG=<tag> $0" >&2
    exit 1
fi

if [ -n "${LLAMA_CPP_SHA256:-}" ]; then
    if command -v sha256sum >/dev/null 2>&1; then
        ACTUAL="$(sha256sum "$TMP/archive.tar.gz" | cut -d' ' -f1)"
    else
        ACTUAL="$(shasum -a 256 "$TMP/archive.tar.gz" | cut -d' ' -f1)"
    fi
    EXPECTED="$(printf '%s' "$LLAMA_CPP_SHA256" | tr '[:upper:]' '[:lower:]')"
    if [ "$ACTUAL" != "$EXPECTED" ]; then
        echo "ERROR: checksum mismatch -- expected $EXPECTED, got $ACTUAL." >&2
        echo "  Archive removed, nothing installed." >&2
        exit 1
    fi
    echo "Checksum verified."
fi

tar -xzf "$TMP/archive.tar.gz" -C "$TMP"

EXTRACTED_DIR="$(find "$TMP" -maxdepth 1 -type d -name 'llama-*' | head -1)"
if [ -z "$EXTRACTED_DIR" ] || [ ! -f "$EXTRACTED_DIR/$BIN_NAME" ]; then
    echo "ERROR: archive downloaded but contains no '$BIN_NAME' binary." >&2
    echo "  This release's prebuilt bundle may not ship it -- build from source" >&2
    echo "  instead (docs/product/slm-feature.md)." >&2
    exit 1
fi

mkdir -p "$DEST_DIR"
# llama-completion dynamically links the bundle's own libllama/libggml/libmtmd
# .so files -- copy the whole extracted directory, not just the binary.
cp -R "$EXTRACTED_DIR"/. "$DEST_DIR/"
chmod +x "$DEST_DIR/$BIN_NAME"

echo "Installed: $DEST_DIR/$BIN_NAME"
echo
echo "Add to your shell profile (or export before running weave ask --generate):"
echo "  export WEAVE_LLM_BIN=\"$DEST_DIR/$BIN_NAME\""
