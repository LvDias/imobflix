# Merging, exporting and anonymizing

Built by C8 (`usecases/privacy`, `PostgresPrivacyRepository`, `infra/http/privacy`). Used by W7. Criteria 69 to 72 of `product/phase-2.md`.

## Routes

All need `customer:manage` (owner and admin) and the web channel.

| Route | Body | Answer |
|---|---|---|
| `POST /contacts/{id}/merge` | `version`, `other_id`, `other_version` | `{ id, version }` of the one that stays (`{id}`) |
| `POST /contacts/{id}/exports` | none; also needs `customer:document` | everything kept about the person, as JSON; the browser saves the file |
| `POST /contacts/{id}/anonymize` | `name`, typed to confirm | 204 |

- **Merge:** 409 `conflict` when one of them changed after the comparison; 422 on `document` when the CPF or CNPJ differ; 422 `opposite_sides`, with `error.deal`, when one buys and the other sells in the same deal.
- **Anonymize:** 422 on `name` when it is another name (case, accents and spaces do not matter); 409 `retention_period`, with `closed_on` and `allowed_on`, when the person is in a deal closed less than 5 years ago. The date is checked before the name.
- After anonymizing, `GET /contacts/{id}` answers `Pessoa removida` with `anonymized_on`, and every other route of the contact answers 404. After a merge, the old link answers 404.

## Every table of `customers` with data of the person

The test `every_column_was_looked_at_by_the_erasure_the_export_and_the_merge` fails when a table or column is created. Decide the three columns below, change the repository, this list and the list of the test.

| Table | Merge | Export | Anonymize |
|---|---|---|---|
| `contacts` | fills what is empty; the other one is removed with `merged_into_id` | whole, plus `merged_contacts` | name becomes `Pessoa removida`; everything else is emptied, also in the merged ones. Type, first contact, source and legal basis stay |
| `leads` | moves | whole | emptied except intent, source and date |
| `lead_submissions` | follows the lead | consents | `page_url` erased; date, form and text version stay as proof |
| `lead_forms`, `lead_form_consents` | no | text accepted | belong to the broker |
| `activities` | moves | of the person, and of the deals with nobody else | `body` erased, same rule |
| `follow_ups` | moves | of the person | `action` erased; open ones removed |
| `contact_documents` and the object in the bucket | moves | list, without the content | of the person, and of the deals with nobody else: name erased, row removed, object deleted after the commit. If that fails, the 6-hour cleanup deletes it |
| `contact_labels` | moves, without repeating | names | deleted |
| `deal_parties` | moves; the strongest role stays | role of the person | stays, pointing to `Pessoa removida` |
| `deals` | version goes up | property, stage, value, dates; texts only with nobody else in it | with nobody else: `description`, `contract_url` and `external_reference` erased. Property, amounts and dates stay |
| `deal_checklist_items` | no | only with nobody else in the deal | same rule: text erased and removed |
| `stages`, `labels`, `deal_labels`, `deal_assignees` | no | stage name | no data of the person |

Rows already removed are treated too. Outside `customers`, the outbox and the audit only ever had masked values, and keep them.

## Rules

- **One transaction each.** Order of the locks: contacts by id, then deals by id. The checks (5 years, who else is in the deal) run after the locks.
- **Whoever writes text about a person must hold the contact or compare the version,** or a form opened before the erasure writes the data back. `contacts::hold` refuses who was merged or anonymized. `activities::update` compares the old text.
- **`contacts::hold_parties`** lets an anonymized person stay in a deal being edited, never enter one.
- **Chain:** merging repoints `merged_into_id` of the older ones to the one that stays, so it is always one step.
- **Never automatic:** nothing anonymizes by date or in a migration.
- Audit: a merge writes `updated` (`merged_contact_id`), `deleted` (`merged_into_id`) and one `updated` per deal; an export writes `revealed`; anonymizing writes `deleted` with `anonymized` and the ids.

## Known limits

- With another person in the deal, its description and comments may still mention who was anonymized.
- A contact removed with "Remover" cannot be anonymized through the screen (pending, `delivery/decisions.md`).
- Backups keep the data until they expire.
