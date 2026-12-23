# Claude on GitHub

With write access, mention `@claude` in an issue, PR comment or review.
A ready PR from a branch in this repository gets an automatic
[review](../.github/workflows/claude-review.yml) when it opens or leaves draft
with at least 300 changed lines. PRs from forks and bots do not. To review a
smaller PR, add the `claude-review` label. To review again, remove the label
and add it back.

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
