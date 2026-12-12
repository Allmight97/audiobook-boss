# Claude on GitHub

Tag `@claude` with a request in an issue or pull request comment, an inline
review comment, a submitted review, or a new issue's title/body. The
`Claude mentions` workflow handles the request. The triggering person must
have write access; the action rejects bot actors and users without it.

Both Claude workflows use a subscription token stored as the repository secret
`CLAUDE_CODE_OAUTH_TOKEN`. To replace a rejected or expired token, run these
commands locally, then paste the token printed by the first command into the
second command's hidden prompt:

```sh
claude setup-token
gh secret set CLAUDE_CODE_OAUTH_TOKEN --repo Allmight97/audiobook-boss
```

Paste only the token, without quotes or surrounding instructions. Keep it out
of comments, logs, and committed files. A `401 Invalid bearer token` error
means Anthropic rejected the stored credential; rerunning with the same secret
does not repair it.

To check authentication without posting comments or changing files (must pass
before testing `@claude` on a real request):

```sh
gh workflow run claude.yml --repo Allmight97/audiobook-boss --ref main
```

The `Claude review` workflow (`claude-review.yml`) runs only on pull requests,
never on pushes to `main`. It triggers when a pull request opens ready, leaves
draft, or gets the `claude-review` label—never per push. It skips drafts,
forks, bot actors, and (unless labeled) pull requests under 300 changed lines.
Remove and re-add `claude-review` to request another review. A review that
posts nothing fails its job.

Turn automatic review off or on with:

```sh
gh workflow disable claude-review.yml --repo Allmight97/audiobook-boss
gh workflow enable claude-review.yml --repo Allmight97/audiobook-boss
```
