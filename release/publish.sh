#!/bin/bash
# Publishes the three tested Mac downloads as new GitHub releases, signed in as you. Older releases stay as they are.
# Run it in Terminal on a Mac with GitHub's gh tool.
set -euo pipefail
NOTES="https://raw.githubusercontent.com/CartyChris/VibeApp-AI/build/mac-1.6.0/release"
say() { printf '\n\033[1m%s\033[0m\n' "$*"; }
command -v gh >/dev/null || { echo "GitHub's gh tool is missing. Run: brew install gh && gh auth login"; exit 1; }
gh auth status >/dev/null 2>&1 || gh api user >/dev/null || { echo "Run: gh auth login"; exit 1; }
cd "$(mktemp -d)"
have() { gh release view "$2" -R "$1" --json isDraft -q .isDraft 2>/dev/null || true; }   # false = already public

# repo, version, file, title, source commit, run that built and tested it, its artifact, SHA-256 of the file, notes
dmg() {
  say "$4"
  [ "$(have "$1" "$2")" = false ] && { echo "Already published."; return; }
  gh run download "$6" -R "$1" -n "$7"
  echo "$8  $3" | shasum -a 256 -c -
  curl -fsSL "$NOTES/$9" -o "$9"
  gh release create "$2" "$3" -R "$1" --target "$5" --title "$4" --notes-file "$9" --latest
  rm -f SHA256SUMS.txt
}
dmg CartyChris/VibeApp-AI v1.6.0 VibeApp-AI-1.6.0.dmg "VibeApp AI 1.6.0" 86df9fd2d2aea59e71530a27e8812faa9a9220ad 53213595395 VibeApp-AI-1.6.0-mac 0d609003722c2e3d0f3e45a2bfb050e25a2aa25302bbeaa47822fce684f137ea vibeapp.md
dmg CartyChris/Quantize-AI v1.7.0 Quantize-AI-1.7.0.dmg "Quantize AI 1.7.0" ee1dd36d9929a4028bf19c3bdddbe1ccb517c0ef 53218349266 Quantize-AI-1.7.0-mac 5460a80fc2c0eaa0ec436da2251d82a53b433a1ab0fb31d1f0fa64156fbc9341 quantize.md

# Distill Pets builds, tests and attaches its own six files when its version tag appears. It goes public once they are there.
say "Distill Pets 0.13.0"
R=CartyChris/distill-pets-ai-studio; V=v0.13.0; C=d1b9e9b96373de88d59d52712409f5b095e207b7
if [ "$(have $R $V)" = false ]; then echo "Already published."; else
  if [ -z "$(have $R $V)" ]; then
    curl -fsSL "$NOTES/distill.md" -o distill.md
    gh release create $V -R $R --draft --target $C --title "v0.13.0 — Healthier datasets, a lighter studio" --notes-file distill.md
  fi
  gh api "repos/$R/git/ref/tags/$V" >/dev/null 2>&1 || gh api "repos/$R/git/refs" -f ref=refs/tags/$V -f sha=$C >/dev/null
  echo "GitHub is building and testing it once more. Keep this window open."
  for i in $(seq 1 240); do
    n=$(gh release view $V -R $R --json assets -q '.assets|length')
    [ "$n" = 6 ] && break
    s=$(gh run list -R $R --branch $V --limit 1 --json conclusion -q '.[0].conclusion // ""')
    case "$s" in failure|cancelled|timed_out) echo "A check failed, so it stays unpublished. Tell Claude."; exit 1;; esac
    sleep 15
  done
  [ "$n" = 6 ] || { echo "Still building. Run this command again later to finish."; exit 1; }
  gh release edit $V -R $R --draft=false --latest
fi
say "Done. Newest public downloads:"
for r in VibeApp-AI Quantize-AI distill-pets-ai-studio; do gh api "repos/CartyChris/$r/releases/latest" -q '.html_url'; done
