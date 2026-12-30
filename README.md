# ferrite-ime

A cross-platform input method engine built with Rust.

## Project status

The initial requirements interview is complete. The first milestone is a Windows-only, offline Simplified Chinese full-pinyin input loop backed by a reusable Rust core and a Windows TSF adapter.

See [REQUIREMENTS.md](REQUIREMENTS.md) for the agreed MVP scope, architecture boundaries, and acceptance criteria.

## Direction

The core will remain platform-independent so Linux and macOS adapters can be considered later. The MVP prioritizes daily personal use, low latency, local dictionary lookup, local frequency learning, and predictable configuration over broad platform coverage.
