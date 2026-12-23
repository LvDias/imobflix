# Who brought the customer, and who sees it

Built by T3. Only in an agency (`Workspace` of kind `agency`). In an individual account no column below is written, no field below is answered, and everybody with `customer:read` sees every customer, as always.

## The rule

- **`customer:read_all`** opens everything: every role of an individual account with customer access, and only owner and admin of an agency.
- Without it, a person sees the customers they brought (`owner_member_id`) or attend (`assignee_member_id`), and the deals they are in charge of. Everything else answers like a record that does not exist.
- Being in a deal does not open the whole customer: the party comes with `access: "deal"`, without what the person could not open, and what is missing to close is only `restricted`. In that deal the person still schedules follow-ups and sends files (`targets::scope_of_contact`); putting the customer in another deal is refused.
- The rule fails closed: an `Actor` without the permission and without a known membership sees nothing.

**One place each:** `application/scope.rs` turns the `Actor` into a `Scope`; `infra/database/scope.rs` writes the SQL. Repositories take a `Scope`, not a `workspace_id`. Never write `owner_member_id` or `deal_assignees` in a `WHERE` of visibility elsewhere. Another module asks `customers` (`deal_names`), never the tables.

A new customer route needs a case in `every_customer_route_hides_the_customer_of_another_broker` (`app/src/tests/customer_ownership.rs`), or that test fails.

## Who filled what

`contact_data_facts` has one row per contact, block (document, RG, address, birth date, marital status, profession) and member who filled it. **What is not written there cannot be recovered later.**

- Correcting what the broker who brought the customer filled keeps their last value, encrypted, in `kept_value`, for 30 days. The 6-hour cleanup erases the value; the fact and its date stay.
- Emptying it is 409 `refused` for anybody else.
- A merge between contacts of different origins is 409, and so is one that would drop the broker's value. A broker merges only two customers they brought.
- After a merge, a block has only the facts of the contact its value came from. When a deal the person does not see puts the two on opposite sides, the refusal is 409 without the deal. The contact that stays takes the person in charge of the other when it has none, and the audit says who. When both have one, the person in charge of the contact that goes loses the access, and the merge screen has to say so before it is confirmed.
- `contact_documents.sender_member_id` says who sent a file; the file sent by who brought the customer is removed only by them (409).
- The export brings `kept_values`; anonymizing deletes the facts.
- A customer from a site form belongs to the agency and has nobody in charge.

## What owner and admin do, and the broker

- `PUT /contacts/{id}/assignee`: only owner and admin. The one before loses the access they had only by this, and their follow-ups without a deal go to "Sem responsável" with `assignee: null` (`still_attends`), the same as after a merge or after leaving a deal. Who brought the customer does not change and still sees them. The audit has the ids of the one before and the new one. A person who already attends the same document is 409 `refused`.
- `PUT /follow-ups/{id}`: an `assignee_id` that is sent is a choice and has to see the customer or, when there is one, the deal, even when it is the one already stored (422). Null or omitted keeps whoever is stored, to edit the text or the date of one that is nobody's; moving it to another customer or deal checks that person again. Someone else handing it over in the meantime is a 409. In an agency, `contact.access` says whether the reader can open the customer.
- `POST /contacts/{id}/restore-data`: who brought the customer goes back to the value kept for one block. Neither the answer nor the audit says the value.
- `GET /contacts/ownership-reviews`: contacts registered with "Eu trouxe". `is_repeated` is worked out in each query, against older contacts of the agency with the same document or WhatsApp. A reviewed contact comes back if it becomes repeated later (`POST /contacts/{id}/ownership-review` keeps what the person saw). Limit: one reviewed as repeated never comes back, not even if it repeats another contact later.
- `origin.repeated` in `getContact`: other contacts with the same document; the same WhatsApp alone does not count, because families share it. It never goes to a broker, not even empty.
- Exports: 10 per person per hour and, in an agency, 50 per day. The numbers are constants in `usecases/privacy/export.rs`.

## One CPF per person

| Index | Refuses the same document twice |
|---|---|
| `contacts_document_without_ownership_unique` | in the account, for contacts without ownership (all of an individual account) |
| `contacts_document_of_broker_unique` | for the broker who brought it |
| `contacts_document_of_agency_unique` | for the person in charge, in customers of the agency |

The document of a colleague's customer is accepted and says nothing about it.

## Going back

Migrations are forward only. The version before this one runs on the new schema while no agency exists. `contacts_document_unique` can be created again only while no account has the same live document twice:

```sql
SELECT workspace_id, document FROM customers.contacts
WHERE document IS NOT NULL AND deleted_at IS NULL GROUP BY 1, 2 HAVING count(*) > 1;
```

With a row there, keep the new indexes or restore the backup made before the deploy. Never delete contacts to make the old index fit.
