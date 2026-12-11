# git-movie build, test and deploy tasks. Run `just` to list recipes.

bin := "git-movie"

default:
    @just --list

# Fast type check of every crate and test.
check:
    cargo check --workspace --all-targets

# Debug build.
build:
    cargo build --workspace

# Optimized binary at target/release/git-movie.
release:
    cargo build --release -p git-movie

# All tests. The render smoke test needs ffmpeg and ffprobe; it skips itself without them.
test:
    cargo test --workspace

# Regenerate the golden storyarc.md after an intended change, then review the diff.
golden:
    UPDATE_GOLDEN=1 cargo test -p git-movie-core --test pipeline
    git diff --stat crates/git-movie-core/tests/golden

# Draw every visual kind to PNGs in DIR for a look.
stills dir="target/stills":
    GIT_MOVIE_STILLS={{ absolute_path(dir) }} cargo test -p git-movie-render --test stills
    @echo "frames are in {{ dir }}"

# Formatting and clippy, as CI would run them.
lint:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings

fmt:
    cargo fmt --all

# Everything that must pass before a commit.
ci: lint test

# Copy the release binary to a directory on PATH (default ~/.local/bin).
deploy dest="~/.local/bin": ci release
    #!/usr/bin/env bash
    set -euo pipefail
    dest="{{ dest }}"
    dest="${dest/#\~/$HOME}"
    mkdir -p "$dest"
    install -m 755 "target/release/{{ bin }}" "$dest/{{ bin }}"
    echo "deployed $dest/{{ bin }}"
    case ":$PATH:" in
        *":$dest:"*) "$dest/{{ bin }}" --version ;;
        *) echo "note: $dest is not on PATH" >&2 ;;
    esac

# Remove the deployed binary.
undeploy dest="~/.local/bin":
    #!/usr/bin/env bash
    set -euo pipefail
    dest="{{ dest }}"
    rm -f "${dest/#\~/$HOME}/{{ bin }}"

# Set the workspace version, e.g. `just bump 0.2.0`.
bump version:
    sed -i '' 's/^version = ".*"/version = "{{ version }}"/' Cargo.toml
    cargo check --workspace --quiet
    @echo "version is now {{ version }}; commit Cargo.toml and Cargo.lock on their own"
