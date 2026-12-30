#!/usr/bin/env bash
# Which CI jobs a change needs (.github/workflows/ci.yml), from the changed
# paths, one per line on stdin. Prints two lines for $GITHUB_OUTPUT:
#
#   code=true  something other than a document changed: lint and the client site
#   sim=true   something the simulation's tests depend on may have changed
#
# Only the document and viewer paths named here skip the simulation's tests.
# Any path this file does not know runs everything.
set -euo pipefail
code=false
sim=false
while IFS= read -r path || [ -n "$path" ]; do
  case "$path" in
    "") ;;
    *.md | docs/* | LICENSE) ;;
    viewer/* | web/*) code=true ;;
    *) code=true; sim=true ;;
  esac
done
echo "code=$code"
echo "sim=$sim"
