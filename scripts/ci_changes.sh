#!/usr/bin/env bash
# The paths a CI run has to cover, one per line, for scripts/ci_scope.sh.
#
# Usage: scripts/ci_changes.sh <event name> <last green sha of main, or empty>
#
# A pull request covers its whole diff: HEAD is GitHub's merge commit and its
# first parent is the base branch. A push to main covers everything since the
# newest commit of main whose CI run passed, not since the previous push. A
# document commit on top of a failed or cancelled engine commit therefore still
# runs the engine's tests, and cannot give release.yml a green run without them.
# With no usable base, every tracked file is listed, so everything runs.
set -euo pipefail
event="${1:?usage: scripts/ci_changes.sh <event name> [last green sha]}"
green="${2:-}"
base=""
case "$event" in
  pull_request) base="HEAD^1" ;;
  push) if [ -n "$green" ] && git merge-base --is-ancestor "$green" HEAD 2> /dev/null; then base="$green"; fi ;;
esac
if [ -n "$base" ]; then
  # --no-renames lists both ends of a move, so moving a source file into docs/
  # still counts as a source change.
  git diff --name-only --no-renames "$base" HEAD
else
  git ls-files
fi
