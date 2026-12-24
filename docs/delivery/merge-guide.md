# Merge guide

How to put the open pull requests in `main`, one at a time, and end with the tree that was tested. Rehearsed on 2026-12-24 from `main` `3c6f6deb`, with the heads in the table. Only in `cloud/rehearsal-all`, like `joining-fixes.md`.

- `cloud/merge-main` has one commit for each pull request, in this order. Each one is what `main` must be after that step.
- `cloud/merge-<number>` exists for the 22 pull requests that do not enter by themselves. It is the pull request with `main` and the fixes already in.
- **#129 never enters.** It is the way back from #114, and only while #114 is the newest in `main`.
- **#125 and #127 close without entering**, right after #130, which has both.
- Nothing here publishes. A deploy needs the GO of Luan.

## Before starting

1. Nobody else merges into `main` until the end. If somebody did, or a pull request got a commit after the head of the table, stop: that step has to be rehearsed again.
2. `git fetch origin '+refs/heads/*:refs/remotes/origin/*'`

## Each step

**1. Check `main`.** `<before>` is the commit of the previous step in the table (`3c6f6deb` in the first). It must print nothing:

```
git fetch origin '+refs/heads/*:refs/remotes/origin/*'
git diff --stat <before> origin/main
```

**2. Prepare the pull request.** On GitHub: base `main` (the table says which ones point to another branch), and "Ready for review" if it is a draft. Then:

- **"update" in the table:** press "Update branch", if GitHub offers it.
- **"branch" in the table:** take the prepared one. `-s ours` keeps its files as they are, which is right only because step 1 printed nothing:

```
git checkout -B step origin/cloud/merge-<number>
git merge -s ours origin/main -m "Take main"
git push origin step:<branch of the pull request>
```

If the push is refused, the pull request has a new commit. Do not force it: stop.

**3. Wait for the CI, all green, and press "Squash and merge".**

**4. Check before the next one.** `<after>` is the commit of this step. It must print nothing:

```
git fetch origin '+refs/heads/*:refs/remotes/origin/*'
git diff --stat <after> origin/main
```

Then what the column "Before the next one" says. If something is printed, do not go on.

## The order

| Step | Pull request | Head used | How | `<after>` | Before the next one |
|---|---|---|---|---|---|
| 1 | #114 Let a person take part in several accounts (T4b) | `450f7b8d` | update | `928d0978` | 1 new migration. **Stop here and publish**, with `docs/ops/next-deploy.md`. This is the only moment in which #129 is a way back. Go on only when the version on the air is checked |
| 2 | #158 Stop the tests that failed by chance | `66bd4723` | branch, into `test/whole-values` | `91514bf7` | Nothing more |
| 3 | #121 Leave no password in a stopped page and hold a CPF typed after a name | `783495c3` | update | `16241f5c` | Nothing more |
| 4 | #116 Specify the chat with Claude inside Imobflix | `302df270` | update | `92bdcd59` | Nothing more |
| 5 | #120 Add the reading tools of the chat with Claude | `a634265f` | update | `e65a2d2f` | Nothing more |
| 6 | #123 Back up every day and stop Postgres from restarting on a slow health check | `4e2ace00` | update | `a439e3c1` | The next deploy creates both Postgres containers again, once |
| 7 | #157 List four optional variables in the deploy guide | `612fbbe2` | update | `388e495a` | Nothing more |
| 8 | #128 Give each installment on a card its own invoice | `4459f2a1` | update | `1f3810d9` | Nothing more |
| 9 | #132 Ask the day a loan is due when the date leaves a doubt | `4851c943` | update | `3c01ac03` | Nothing more |
| 10 | #133 Limit files and codes, and end invitations with who sent them | `3ea84a07` | branch, into `feat/security-limits` | `b1cfaea0` | Nothing more |
| 11 | #130 Let the owner open their personal books to their own chat | `b0ac8b45` | branch, into `feat/assistant-personal-books` | `ed95532c` | 3 new migrations. Close #125 (screens and text are in) and #127 (its whole content is in: nothing left to merge). The chat stays off without `ANTHROPIC_API_KEY` |
| 12 | #136 Answer a question of the chat with a simulated model | `bb596e09` | branch, into `feat/assistant-loop`. Change the base (`feat/assistant-personal-books`) | `72912d67` | 1 new migration |
| 13 | #150 Reserve the cost of each call to the model before it goes out | `26037a7e` | branch, into `feat/assistant-spend`. Change the base (`feat/assistant-loop`) | `6d810d47` | 3 new migrations |
| 14 | #138 Let each person read and erase their conversations with the chat | `15a73db8` | branch, into `feat/assistant-conversations-ui`. Change the base (`feat/assistant-personal-books`) | `8dcbe0ad` | End of the chat: run the whole backend suite |
| 15 | #122 Let a broker keep a say over the customers they brought (T5) | `24d3c13d` | branch, into `phase-4/ownership-and-erasure` | `15c2a9a8` | 5 new migrations |
| 16 | #134 Ask whether a deal closed after a request to erase keeps the data | `6c704989` | branch, into `feat/erasure-holds`. Change the base (`phase-4/ownership-and-erasure`) | `3bf413b5` | 1 new migration |
| 17 | #146 Show what would go, wait and stay if a broker left the agency | `d482804c` | branch, into `feat/departure-preview`. Change the base (`phase-4/ownership-and-erasure`) | `5c99ad2b` | Nothing more |
| 18 | #151 Bound the departure preview and count only the deals the broker can open | `bd6b866c` | branch, into `feat/departure-preview-limits`. Change the base (`feat/departure-preview`) | `67e2d7e9` | Nothing more |
| 19 | #154 Preview what goes and what stays when a broker leaves the agency | `6c455681` | branch, into `feat/departure-screens`. Change the base (`feat/departure-preview-limits`) | `89db7f23` | Nothing more |
| 20 | #147 Skip in the CI the side that a pull request does not touch | `37451f65` | update | `18a41a57` | The CI now skips the side that a pull request does not touch: in the next ones, check that the jobs that matter ran |
| 21 | #142 Specify new legal texts and the person's own data | `fe7a2704` | update | `5647a2e0` | Nothing more |
| 22 | #141 Prove statement import and reconciliation on the real API | `b9092fa7` | update | `a854b40f` | Nothing more |
| 23 | #145 Bound open statement previews and recurring charges | `c5f18137` | update | `9f15e51f` | Nothing more |
| 24 | #149 Show what came in and what is missing at the top of the finance summary | `e9cb4a62` | branch, into `feat/finance-first-look` | `5be429a6` | Nothing more |
| 25 | #131 Close the second part of properties and specify referrals and reviews | `442272a0` | branch, into `docs/properties-p2` | `2934e3e2` | Nothing more |
| 26 | #144 Say in each e-mail what it is, what to do and how to be sure | `98fff747` | branch, into `feat/message-texts` | `3344cff6` | Nothing more |
| 27 | #137 Add a switch that closes new sign-ups | `eb5a333f` | branch, into `feat/sign-up-switch` | `6559dce2` | Leave `SIGN_UP_OPEN` out: sign-up stays open |
| 28 | #148 Lead a new account to its first customer and fit the phone menu | `ed9d6f79` | branch, into `fix/first-use-gaps` | `dd2b7d14` | Nothing more |
| 29 | #140 Ask everybody to accept a new version of the terms | `7f4e6062` | branch, into `feat/terms-acceptance` | `52a63cc8` | 2 new migrations. Leave `TERMS_VERSIONS` out: nobody is asked for new terms |
| 30 | #135 Register properties, off by configuration | `a6a814cd` | branch, into `feat/properties` | `dfc4746b` | 1 new migration. Leave `PROPERTIES_ENABLED` out: Imóveis stays off |
| 31 | #139 Keep the privacy notice with each text of the public form | `ff8d5630` | branch, into `feat/site-form-notice` | `2ecb7de7` | 1 new migration |
| 32 | #153 Show the submissions of the site in the record of the customer | `fc9ec04b` | branch, into `feat/contact-consents-screen`. Change the base (`feat/site-form-notice`) | `83e0173d` | Nothing more |
| 33 | #152 Say in the comparison of a merge when the hidden documents differ | `f981e202` | branch, into `feat/merge-comparison` | `1b787f33` | Nothing more |
| 34 | #155 Lead the person on where a finance screen used to stop | `0f77746b` | update | `388a5640` | Nothing more |
| 35 | #156 End a membership and hide what leaves with the broker | `08676dda` | branch, into `feat/departure`. Change the base (`feat/erasure-holds`) | `a5d59959` | 3 new migrations. End: run the whole backend suite. `git diff --stat origin/cloud/merge-main origin/main` prints nothing |

## What each prepared branch solves

"Generated" is `frontend/openapi.json` and `frontend/lib/api/schema.d.ts`, made again with `make openapi`. The conflicts are the ones that Git shows when the pull request takes `main` after the squash of the ones before: a pull request on top of another one shows many, because Git no longer knows that the content is the same. They are not decisions.

### #158

- **Conflicts, 1 file**: `backend/app/src/tests.rs`.
- `backend/app/src/tests.rs`: keep the line of #114, which looks for "Internet" and "Condomínio", and the rest of #158.

### #133

- **Conflicts, 5 files**: `backend/app/src/http.rs`, `backend/app/src/tests.rs`, `backend/crates/auth/src/infra/http/tests.rs`, `docs/conventions/auth-base.md`, `docs/ops/next-deploy.md`.
- `docs/ops/next-deploy.md`, row "Variables": one sentence with the variables of all. The same in #130, #137, #140 and #135.

### #130

- **Conflicts, 22 files**: see `git show --cc origin/cloud/merge-130`.
- Before `main`, take the screens of #125: `git merge 799975bf`. Already in `cloud/merge-130`.
- New, not in `joining-fixes.md`: `frontend/e2e/assistant.spec.ts` and `frontend/features/assistant/components/assistant.test.tsx` need the four fields that #130 adds to the chat, or the types fail until #138. The lines are the ones of #138.
- `backend/app/src/tests/assistant_settings.rs`: `http::router` also takes the limits of files of #133.
- `5617ddd9`, the part of the chat in `several-accounts.spec.ts`..

### #136

- **Conflicts, 32 files**: see `git show --cc origin/cloud/merge-136`, and generated.

### #150

- **Conflicts, 36 files**: see `git show --cc origin/cloud/merge-150`, and generated.

### #138

- **Conflicts, 44 files**: see `git show --cc origin/cloud/merge-138`, and generated.
- `a00c1c64`: `conversations.test.tsx`.

### #122

- **Conflicts, 14 files**: see `git show --cc origin/cloud/merge-122`, and generated.
- `backend/app/src/uploads.rs`: the two routes of a written request also count in the limits of files of #133.

### #134

- **Conflicts, 61 files**: see `git show --cc origin/cloud/merge-134`, and generated.

### #146

- **Conflicts, 61 files**: see `git show --cc origin/cloud/merge-146`, and generated.
- `5617ddd9`, the part of the departure in `several-accounts.spec.ts`.
- Order of the `pub use` lines in `customers/src/enterprise/entities/mod.rs` (`cargo fmt`).

### #151

- **Conflicts, 66 files**: see `git show --cc origin/cloud/merge-151`, and generated.

### #154

- **Conflicts, 61 files**: see `git show --cc origin/cloud/merge-154`, and generated.

### #149

- **Conflicts, 1 file**: `frontend/features/customers/closing/components/ending-sheet.test.tsx`.
- `a00c1c64`: `finance-first-look.spec.ts`.

### #131

- **Conflicts, 1 file**: `docs/delivery/decisions.md`.

### #144

- **Conflicts, 1 file**: `backend/crates/auth/src/application/usecases/notice/send_due.rs`.
- `09e469a0`: `backend/app/src/tests.rs`, "na conta".

### #137

- **Conflicts, 8 files**: `backend/crates/auth/src/infra/http/invitation/mod.rs`, `backend/crates/auth/src/infra/http/sign_up/mod.rs`, `backend/crates/auth/src/infra/http/tests.rs`, `deploy/compose.e2e-agency.yml`, `deploy/compose.e2e.yml`, `docs/delivery/decisions.md`, `docs/ops/next-deploy.md`, `frontend/e2e-stack/stack.ts`.

### #148

- **Conflicts, 8 files**: `docs/delivery/decisions.md`, `docs/product/screens/members.md`, `docs/product/screens/phase-2-contacts.md`, `docs/product/screens/workspace-creation.md`, `frontend/app/(app)/page.tsx`, `frontend/components/shared/app-shell.tsx`, `frontend/features/customers/agenda/components/home-blocks.tsx`, `frontend/features/workspace/components/create-workspace-page.tsx`.
- `5617ddd9`: `erasure-notices.test.tsx`.
- `b6fa9e76`: three screen specs.

### #140

- **Conflicts, 19 files**: see `git show --cc origin/cloud/merge-140`, and generated.
- `09e469a0` and `c793d26c`: `old_data.rs`.
- `ede11be8`: conversations while new terms wait.
- `19541d74`: `restore.rs`, going back keeps the acceptances.
- `5617ddd9`, `terms` in `several-accounts.spec.ts`.
- `terms_routes.rs`: asking whether sign-up is open (`GET /api/sign-ups`, #137) stays open while new terms wait.
- `docs/ops/restore-keep.sql`, its guide and `restore/columns.txt`: the three tables of the terms.
- `backend/app/src/tests/terms.rs`: `http::router` takes the chat and the limits of files.

### #135

- **Conflicts, 19 files**: see `git show --cc origin/cloud/merge-135`, and generated.
- `09e469a0`: `assistant_locks.rs`.
- `a00c1c64`: `account.test.tsx` and `create-workspace-page.test.tsx`.
- `5617ddd9`, the properties in `several-accounts.spec.ts`.
- `backend/app/src/tests/properties.rs`: `http::router` takes the chat and the limits of files.

### #139

- **Conflicts, 8 files**: `backend/app/src/members.rs`, `backend/app/src/tests.rs`, `backend/app/src/tests/busy_tables.rs`, `backend/crates/customers/src/application/ports/fakes.rs`, `backend/crates/customers/src/application/ports/member_directory.rs`, `backend/crates/customers/src/enterprise/entities/mod.rs`, `docs/delivery/decisions.md`, `docs/product/phase-2.md`, and generated.
- `797ad277`: `busy_tables.rs` with the three tests.
- `departure_columns.rs`, `restore/columns.txt`, `docs/ops/restore-keep.sql` and its guide: the notice and the policy of the site form.

### #153

- **Conflicts, 6 files**: `backend/app/src/members.rs`, `backend/crates/customers/migrations/20261224140000_customers_form_notice.sql`, `backend/crates/customers/src/application/ports/fakes.rs`, `backend/crates/customers/src/application/ports/member_directory.rs`, `backend/crates/customers/src/enterprise/entities/mod.rs`, `docs/delivery/decisions.md`, and generated.
- `5617ddd9`: `contact-page.test.tsx`.
- `91394063`: `phase-2-contacts.md`.

### #152

- **Conflicts:** only generated.

### #156

- **Conflicts, 82 files**: see `git show --cc origin/cloud/merge-156`, and generated.
- `1748102f`: a held customer is refused before the origins are compared.
- `a00c1c64`: labels in `customer-parts-sheet.tsx`.
- `01a6702e`: `restore.rs`.

## What was checked

- **Each step:** format, clippy of the whole workspace, `make openapi`, types and lint, only on the side that the pull request touches. No failure.
- **Backend suite:** 1,288 tests after #158, 1,413 after #138 and 1,611 after #156, all passing.
- **Unit tests of the frontend, at the end:** 1,951, all passing.
- **The final tree** is the one of `cloud/rehearsal-all`, generated files included. Only two things differ: the test files of #158 that the rehearsal does not have (89fbb1a9 and 66bd4723), and `joining-fixes.md` with this guide, which are only there.
- **Not run in this rehearsal:** Playwright, `e2e-stack`, the build of the frontend, `cargo deny` and the CI itself.

