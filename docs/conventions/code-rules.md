# Code rules

Non-negotiable. Reviewers reject changes that break them.

- Minimal change: do what the task asks and nothing more. No layer, field, module or abstraction "for later".
- No comments inside code.
- Code, identifiers, commits and docs in English. Everything an end user reads (screens, errors, emails, URLs) in pt-BR.
- Rust: no `unwrap()` or `expect()` outside tests; `unsafe_code = "forbid"`; `cargo clippy -- -D warnings`.
- TypeScript: `strict`, no `any`, no non-null `!` outside tests, named exports only, kebab-case file names.
- One short `CLAUDE.md` per folder (about 8 KB max) as an index. Detailed rules live in `docs/`, one subject per file.
- Whoever writes a change does not approve it.
- New dependency only with a written reason in the PR description.
- No real customer, finance or property data in the repository, tests, fixtures, logs or prompts. Tests use invented data.
