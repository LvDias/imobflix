# Two-step verification reset

For a person who lost both the phone and the recovery codes. There is no self-service: whoever does this removes a protection from the account.

## 1. Confirm who is asking

- The request comes from the account's own e-mail address. That alone is not enough: the mailbox may be the thing that was stolen, and it also resets the password.
- Call the phone number stored in the account, never one given in the request, and confirm data that only the owner knows, such as the holder's document.
- In doubt, refuse. Never ask for the password or for a code.

## 2. Reset

Run with `psql`, replacing the e-mail (lower case). It turns the feature off, ends every session and writes the audit record when the person has a workspace. If the e-mail has no two-step verification, `psql` says `no rows returned for \gset`: stop there and `ROLLBACK`.

```sql
\set email 'pessoa@example.com'
BEGIN;
DELETE FROM auth.two_factors t USING auth.users u
 WHERE t.user_id = u.id AND u.email_normalized = :'email'
   AND u.email_verified_at IS NOT NULL AND u.deleted_at IS NULL
RETURNING t.id AS two_factor_id, t.user_id \gset
\echo reset :user_id
UPDATE auth.sessions SET ended_at = now() WHERE user_id = :'user_id' AND ended_at IS NULL;
INSERT INTO audit.records (id, event_id, workspace_id, actor_id, channel, action, entity, entity_id, changes, occurred_at)
SELECT uuidv7(), uuidv7(), workspace_id, user_id, 'web', 'deleted', 'two_factor', :'two_factor_id', '{"by": "support"}', now()
  FROM auth.members WHERE user_id = :'user_id' AND deleted_at IS NULL;
COMMIT;
```

## 3. Afterwards

- Tell the person by the account's e-mail that two-step verification was turned off, and ask them to change the password and turn it on again.
- Keep a note outside the database: date, who asked, how identity was confirmed, who ran it. No codes or documents in it.
