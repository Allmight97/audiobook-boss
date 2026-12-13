#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ "${1:-}" == --version ]]; then
	exec zizmor --version
fi

actionlint
zizmor --offline .github/workflows
