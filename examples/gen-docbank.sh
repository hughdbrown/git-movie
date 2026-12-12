#!/bin/sh


# 1. Configure the model (once)

git-movie doctor --init

# Then replace ~/.git-movie/llm.json with your local model, using the settings that completed a full run earlier:

cat > ~/.git-movie/llm.json <<'EOF'
{
  "model": "spark/qwen4:35b-a3b",
  "providers": {
    "spark": {
      "package": "aisdk:@ai-sdk/openai-compatible",
      "settings": { "baseURL": "http://10.0.0.222:11434/v1", "timeout": 1800000 },
      "body": { "reasoning_effort": "none", "max_tokens": 32000 },
      "models": { "qwen4:35b-a3b": {} }
    }
  }
}
EOF

git-movie doctor --probe

# I chose the local model because docbank looks like a private repo, and this way none of its code leaves your network.
# The starter file also defines claude-code/claude-sonnet-5, if you'd rather use your Claude subscription.

# 2. Generate the movie

cd ~/workspace/hughdbrown/rust/git-movie

git-movie all ~/workspace/kenn-io/docbank --out examples/docbank --target-length 5m
open examples/docbank/movie.mp4

#That writes storyarc.md, storyboard.yaml, script.md, movie.mp4 and movie.srt into examples/docbank/. Change --target-length to taste.
#
#To see the cost first, add --dry-run to the all command; it prints the planned model calls and token estimate and writes nothing.
#
#To edit and re-render without calling the model again:

# $EDITOR examples/docbank/script.md
git-movie film examples/docbank/storyboard.yaml examples/docbank/script.md --out examples/docbank/movie.mp4

