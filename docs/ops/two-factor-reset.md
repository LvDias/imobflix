# Two-step verification reset

For a person who lost both the phone and the recovery codes. There is no self-service: whoever does this removes a protection from the account.

## 1. Confirm who is asking

- The request comes from the account's own e-mail address. That alone is not enough: the mailbox may be the thing that was stolen, and it also resets the password.
- **Call the person,** in a common call, at a number that we already had before the request, never one given in it. Ask without telling: "Você me pediu alguma coisa sobre o Imobflix? O quê?" They have to say by themselves what they asked for.
- Without such a number, or if the answer does not match, do nothing and ask for help. If nobody answers, call again another day.
- Then run the command of step 1 of `erase-account.md`, before the next item, which changes the password. If it says to stop, stop.
- Before step 2, have the person reset the password at `/recuperar-senha`. After the reset the password alone signs in, so a stolen one would let the thief in first. With two-step verification still on, the new password opens no session.
- In doubt, refuse. Never ask for the password, a code, the CPF or a photo of a document, not even as proof.

## 2. Reset

On the server, with the e-mail shown in the account (case does not matter; keep dots and anything after a `+`). **Somebody else chose this e-mail, and an address may carry commands for the server. Never put it inside a command.** Copy this line alone and press Enter. Nothing shows. Then type the e-mail, by hand, and press Enter:

```
read -r E_MAIL
```

Now this one, changing only `<postgres>`, the container of the database. It is one statement: it turns the feature off, ends every session, queues the e-mail that tells the person and writes the event in the record that only the person reads (Configurações → Segurança). No account gets an audit record.

```
docker exec -i <postgres> psql -v ON_ERROR_STOP=1 -v email="$E_MAIL" -U imobflix -d imobflix <<'SQL'
WITH reset AS (
    DELETE FROM auth.two_factors t USING auth.users u
     WHERE t.user_id = u.id AND lower(u.email) = lower(:'email')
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
), recorded AS (
    INSERT INTO auth.person_events (id, user_id, event, channel, occurred_at)
    SELECT uuidv7(), user_id, 'two_factor_disabled', 'system', now() FROM reset
    RETURNING id
)
SELECT reset.user_id, (SELECT count(*) FROM ended) AS sessions_ended, (SELECT count(*) FROM recorded) AS recorded
  FROM reset;
SQL
```

One row means it is done. No row means nothing changed: the e-mail is not the one of a verified account, or two-step verification is already off.

## 3. Afterwards

- The account's e-mail receives the notice that two-step verification was turned off. Ask the person to turn it on again.
- Keep a note outside the database: date, who asked, how identity was confirmed, who ran it. No codes or documents in it.
