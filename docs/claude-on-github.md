# Claude on GitHub

With write access, mention `@claude` in an issue, PR comment or review.
For automatic [PR review](../.github/workflows/claude-review.yml), open a
ready PR or mark a draft ready. To request another review or review a small
PR, remove and reapply the `claude-review` label on a ready PR.

## Renew access

Both workflows share CLAUDE_CODE_OAUTH_TOKEN. For an invalid bearer token,
run these commands from this checkout. Paste only the new token into the
second command's hidden prompt. Keep it out of logs and comments.

```sh
claude setup-token
gh secret set CLAUDE_CODE_OAUTH_TOKEN
```

Test authentication before making a real request. This runs the
[authentication check](../.github/workflows/claude.yml) without posting.

```sh
gh workflow run claude.yml --ref main
```
