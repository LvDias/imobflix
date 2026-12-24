# Joining fixes

Only for the rehearsal of every open pull request (`cloud/rehearsal-all`). Each fix below makes sense only with both pull requests of its pair. Apply it in the one that enters last, when it takes the new `main`: take the file of the commit, or `git show <commit> -- <file>`.

The order is the one of the rehearsal: 121, 116, 120, 123, 128, 132, 133, 114, 130, 125, 127, 136, 150, 138, 122, 134, 146, 151, 154, 147, 142, 141, 145, 149, 131, 144, 137, 148, 140, 135, 139, 153, 152, 155, 156. If the order changes, the fix goes to whichever of the pair enters last.

**To merge for real, follow `merge-guide.md`:** #114 enters first, and its branches already have every fix below.

#125 closes without entering: its text is in #130 and its screens are in #138, which has a later version of them.

## Commits after the merges

| Commit | Pair | File | What | Apply in |
|---|---|---|---|---|
| `a00c1c64` | #149, #134 | `frontend/e2e/finance-first-look.spec.ts` | the invented deal has `erasure_request_ids` | #149 |
| `a00c1c64` | #138, #136 | `frontend/features/assistant/components/conversations.test.tsx` | the messages have the fields of an answer (`answer_to`, `links` and the others) | #138 |
| `a00c1c64` | #135, #114 | `frontend/features/session/components/account.test.tsx`, `frontend/features/workspace/components/create-workspace-page.test.tsx` | the person has `properties_enabled` | #135 |
| `a00c1c64` | #156, #154 | `frontend/features/customers/departure/components/customer-parts-sheet.tsx` | labels of name, WhatsApp and e-mail | #156 |
| `a00c1c64` | all | `frontend/openapi.json`, `frontend/lib/api/schema.d.ts` | generated: run `make openapi`, do not copy | each one |
| `09e469a0` | #144, #114 | `backend/app/src/tests.rs` | the charge e-mail says "na conta" and that Imobflix is not charging | #144 |
| `09e469a0` | #135, #122 | `backend/app/src/tests/assistant_locks.rs` | the routes of properties answer 404 in an agency, not 403 | #135 |
| `09e469a0`, `c793d26c` | #140, #114 | `backend/app/src/tests/old_data.rs` | the three tables of the terms are new and come empty. Take the version of `c793d26c` | #140 |
| `1748102f` | #156, #152 | `postgres_privacy_repository.rs`, `privacy_repository.rs` and `http/privacy/mod.rs` of `customers`, `backend/app/src/tests/customer_ownership/departures.rs`, `docs/conventions/customers-privacy.md` | a held customer is refused before the origins are compared, in the merge and in the comparison. Then `make openapi` | #156 |
| `5617ddd9` | #148, #122 | `frontend/features/customers/contacts/components/erasure-notices.test.tsx` | the button says "Tentar novamente" | #148 |
| `5617ddd9` | #153, #148 | `frontend/features/customers/contacts/components/contact-page.test.tsx` | the button says "Tentar novamente" | #153 |
| `5617ddd9` | #127, #114 | `frontend/e2e-stack/several-accounts.spec.ts` | `ofTheChat`, and the conversation in the list of missing readings | #130, which already has the routes of #127 |
| `5617ddd9` | #146, #114 | `frontend/e2e-stack/several-accounts.spec.ts` | `ofADeparture`, `group=goes`, and the customer of the preview in the list of missing readings | #146 |
| `5617ddd9` | #140, #114 | `frontend/e2e-stack/several-accounts.spec.ts` | `terms` in `ofThePerson` | #140 |
| `5617ddd9` | #135, #114 | `frontend/e2e-stack/several-accounts.spec.ts` | the property of an individual account, its writes, and 404 in an agency | #135 |
| `b6fa9e76` | #148, #122 | `phase-4-erasure-requests.md`, `phase-4-owner-notices.md` and `phase-4-ownership-requests.md` of `docs/product/screens` | the shared button of a failure, which #148 changes, says "Tentar novamente" | #148 |
| `91394063` | #153, #148 | `docs/product/screens/phase-2-contacts.md` | the same, in the submissions of the site | #153 |
| `ede11be8` | #140, #127 | `backend/app/src/terms_routes.rs`, tests `assistant_chat.rs` and `terms.rs`, `docs/delivery/decisions.md`, `docs/product/assistant-chat.md` | each person reads and erases their conversations while new terms wait | #140 |
| `19541d74` | #140, #114 | `backend/app/src/tests/restore.rs` | going back to a backup keeps the acceptances and tells nobody twice | #140 |

`ede11be8` and `19541d74` came with the merges, before the cloud started. How each merge solved its conflicts is in the merge itself: `git show --cc <merge>`.

## Conflicts between the fixes of one pull request and another

| Commit here | Pair | File | How to solve | Apply in |
|---|---|---|---|---|
| `16b3ff7c`, `797ad277` | #139, #140 | `backend/app/src/tests/busy_tables.rs` | each branch creates the file, with the same `gives_up_on`. Take the version of `797ad277`, which has the three tests | #139 |
| `16b3ff7c`, `797ad277` | #140 and #139, #120 | `backend/app/src/tests.rs` | keep every `mod` line, `busy_tables` after the ones of the chat | #140, #139 |
| `01a6702e` | #156, #122 | `backend/app/src/tests/restore.rs` | keep `restored_database` and `check_requests`: take the version of `01a6702e`, without what is of #140 if it has not entered. Done in `cloud/stack-156` | #156 |
| `01a6702e` | #134, #122 | `backend/app/src/tests/restore.rs` | no conflict, but the test fails: #134 has a request to erase one field, so `check_requests` also expects `("erase rg", result, "open", "no", admin)`, the first of the ones to erase. Done in `cloud/stack-134` | #134 |
| `15b18c9f` | #130, #133, #135, #137, #140 | `docs/ops/next-deploy.md`, row "Variables" | one sentence with the variables of all, and `deploy.md`, section 2. Take the row of `15b18c9f` | each one, with only the variables already there |
