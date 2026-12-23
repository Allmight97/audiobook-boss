#!/bin/bash
set -euo pipefail

if [ "${CLAUDE_CODE_REMOTE:-}" != "true" ]; then
	exit 0
fi

repo_root="${CLAUDE_PROJECT_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}"
bash "${repo_root}/scripts/setup.sh" tooling >&2

if [ -n "${CLAUDE_ENV_FILE:-}" ]; then
	exports="$("${repo_root}/scripts/setup.sh" --print-env)"
	printf '%s\n' "${exports}" >>"${CLAUDE_ENV_FILE}"
	eval "${exports}"
fi
