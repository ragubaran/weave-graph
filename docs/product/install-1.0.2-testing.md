# Verifying & Smoke-Testing Weave Graph `v1.0.2` Release Archives

Release **`v1.0.2`** is published on **[GitHub Releases](https://github.com/ragubaran/weave-graph/releases/tag/v1.0.2)** with 12 prebuilt cross-platform archives (`weave` and `weave-custom`), a consolidated `SHA256SUMS.txt` manifest, signed build provenance, and a Sigstore `cosign` signature per archive.

Use this guide to verify archive integrity and confirm the installed binary reports `weave 1.0.2` before deploying it across a team or CI workflow.

## 1. macOS and Linux Release Archives (`.tar.gz`)

Select your platform target and variant (`weave` for Standard / `team`, or `weave-custom` for Self-Hosted / `custom`):

| Platform | Target Triple |
| :--- | :--- |
| Apple Silicon macOS | `aarch64-apple-darwin` |
| Intel macOS | `x86_64-apple-darwin` |
| Linux `x86_64` (GLIBC) | `x86_64-unknown-linux-gnu` |
| Linux `x86_64` (Static MUSL) | `x86_64-unknown-linux-musl` |
| Linux `ARM64` (Static MUSL) | `aarch64-unknown-linux-musl` |

Download the archive and `SHA256SUMS.txt`, verify the SHA-256 digest, and extract:

```bash
VARIANT=weave          # or weave-custom
TARGET=aarch64-apple-darwin
ARCHIVE="${VARIANT}-v1.0.2-${TARGET}.tar.gz"
BASE="https://github.com/ragubaran/weave-graph/releases/download/v1.0.2"

curl -fLO "$BASE/$ARCHIVE"
curl -fLO "$BASE/SHA256SUMS.txt"
grep "  $ARCHIVE$" SHA256SUMS.txt | shasum -a 256 -c -
tar -xzf "$ARCHIVE"
./weave --version
```

On Linux, use `sha256sum -c -`:

```bash
grep "  $ARCHIVE$" SHA256SUMS.txt | sha256sum -c -
```

Move the verified binary onto your `PATH`:

```bash
mkdir -p "$HOME/.local/bin"
mv weave "$HOME/.local/bin/weave"
export PATH="$HOME/.local/bin:$PATH"
weave --version
```

## 2. Windows Release Archives (`.zip`)

Windows release assets (`weave-v1.0.2-x86_64-pc-windows-msvc.zip` and `weave-custom-v1.0.2-x86_64-pc-windows-msvc.zip`) use ZIP archives. In PowerShell:

```powershell
$archive = 'weave-v1.0.2-x86_64-pc-windows-msvc.zip'
$base = 'https://github.com/ragubaran/weave-graph/releases/download/v1.0.2'
Invoke-WebRequest "$base/$archive" -OutFile $archive
Invoke-WebRequest "$base/SHA256SUMS.txt" -OutFile SHA256SUMS.txt

$expected = (Select-String -Path SHA256SUMS.txt -Pattern "  $([regex]::Escape($archive))$").Line.Split(' ')[0]
$actual = (Get-FileHash $archive -Algorithm SHA256).Hash.ToLower()
if ($expected -ne $actual) { throw "SHA-256 mismatch: expected $expected, got $actual" }

Expand-Archive $archive -DestinationPath weave-1.0.2
.\weave-1.0.2\weave.exe --version
```

## 3. Provenance and Signature Verification (new in `v1.0.2`)

Beyond the checksum, each archive carries GitHub build provenance and a Sigstore keyless signature. See [`docs/release.md`](../release.md) "Verifying a downloaded archive" for the exact commands (`gh attestation verify` and `cosign verify-blob`); both were run against the real `v1.0.2` release and passed.

## 4. Disposable Repository Smoke Test

Run this quick end-to-end check in a temporary directory:

```bash
mkdir weave-1.0.2-smoke && cd weave-1.0.2-smoke
git init
printf 'pub fn greet() {}\nfn caller() { greet(); }\n' > lib.rs
weave init --mode single
weave index
weave query 'callers(greet)'
weave report
```

Expected result: `weave index` completes cleanly, `weave query 'callers(greet)'` outputs `caller`, and `weave report` writes summary artifacts.

For day-to-day workflows, continue with [Getting Started](getting-started.md).
