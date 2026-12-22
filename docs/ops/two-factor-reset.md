# Two-step verification reset

For a person who lost both the phone and the recovery codes. There is no self-service: whoever does this removes a protection from the account.

## 1. Confirm who is asking

- The request comes from the account's own e-mail address. That alone is not enough: the mailbox may be the thing that was stolen, and it also resets the password.
- Call the phone number stored in the account, never one given in the request, and confirm data that only the owner knows, such as the holder's document.
- Before step 2, have the person reset the password at `/recuperar-senha`. After the reset the password alone signs in, so a stolen one would let the thief in first. With two-step verification still on, the new password opens no session.
- In doubt, refuse. Never ask for the password or for a code.

## 2. Reset

Run with `psql`, replacing the e-mail with the one shown in the account (case does not matter; keep dots and anything after a `+`). It is one statement: it turns the feature off, ends every session, queues the e-mail that tells the person and writes the audit record when the person has a workspace.

```sql
WITH reset AS (
    DELETE FROM auth.two_factors t USING auth.users u
     WHERE t.user_id = u.id AND lower(u.email) = lower('pessoa@example.com')
       AND u.email_verified_at IS NOT NULL AND u.deleted_at IS NULL
    RETURNING t.id, t.user_id, u.email
), ended AS (
    UPDATE auth.sessions s SET ended_at = now() FROM reset
     WHERE s.user_id = reset.user_id AND s.ended_at IS NULL
    RETURNING s.id
), noticed AS (
    INSERT INTO auth.notices (id, user_id, kind, recipient, occurred_at, next_attempt_at)
    SELECT uuidv7(), user_id, 'two_factor_disabled', email, now(), now() FROM reset
    RETURNING id
), audited AS (
    INSERT INTO audit.records (id, event_id, workspace_id, actor_id, channel, action, entity, entity_id, changes, occurred_at)
    SELECT uuidv7(), uuidv7(), m.workspace_id, m.user_id, 'system', 'deleted', 'two_factor', reset.id, '{"by": "support"}', now()
      FROM reset JOIN auth.members m ON m.user_id = reset.user_id AND m.deleted_at IS NULL
    RETURNING id
)
SELECT reset.user_id, (SELECT count(*) FROM ended) AS sessions_ended, (SELECT count(*) FROM audited) AS audited
  FROM reset;
```

One row means it is done. No row means nothing changed: the e-mail is not the one of a verified account, or two-step verification is already off.

## 3. Afterwards

- The account's e-mail receives the notice that two-step verification was turned off. Ask the person to turn it on again.
- Keep a note outside the database: date, who asked, how identity was confirmed, who ran it. No codes or documents in it.
