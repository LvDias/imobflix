# Backup and restore

For Luan. The commands run on the server, as root. `<project>` is the Compose project EasyPanel created: `docker ps` shows the container names and `docker volume ls` the volumes.

**Do not count on the backups of the EasyPanel panel.** Its documentation offers them for its own [database services](https://easypanel.io/docs/backups/database) and for the volumes of [App and Box services](https://easypanel.io/docs/backups/volumes). Imobflix is a **Compose** service, and [that page](https://easypanel.io/docs/services/compose) mentions none. The backup is `deploy/backup.sh`, run every day by the server. It copies the database and the files, encrypts them with [restic](https://restic.net) and sends them to a storage outside the server.

Evolution's database and files are **not** in this backup. If the server is lost, create the WhatsApp instance again (`deploy.md`, section 3); in `baileys` mode, scan the QR code again.

## Turn it on (once)

You choose the storage. The suggestion is **Backblaze B2**: it takes a key that cannot delete for good, so whoever takes over the server cannot destroy the copies at once. That is still to be proven ("Prove the key").

1. In B2, create a **private** bucket only for this. In **Lifecycle Settings**, choose **Keep prior versions for this number of days: 14**. **No rule by the age of the upload:** restic shares pieces between copies, and such a rule destroys the new ones too. Then, on your computer, with the [`b2` tool](https://b2-command-line-tool.readthedocs.io/en/master/) and the key of the account, create two keys that reach only this bucket:

   ```
   b2 account authorize
   b2 key create --bucket <bucket> imobflix-backup listAllBucketNames,listBuckets,listFiles,readFiles,writeFiles
   b2 key create --bucket <bucket> imobflix-restore listAllBucketNames,listBuckets,listFiles,readFiles
   b2 account clear
   ```

   Do not use the "Read and Write" key of the panel: it can delete. The first key is for the server, the second for the restore test. The key of the account never goes to the server.

   Cloudflare R2 also works, but its documentation has no key that writes without deleting.
2. On the server, put `deploy/backup.sh` in a folder of its own. `<commit>` is the whole hash of a commit that has the file: in a deploy, the one being deployed. `07fa991c` does not have it:

   ```
   mkdir -p /opt/imobflix-backup &&
   chmod 700 /opt/imobflix-backup &&
   cd /opt/imobflix-backup &&
   curl -fsSL -o backup.sh --retry 5 https://raw.githubusercontent.com/LvDias/imobflix/<commit>/deploy/backup.sh &&
   chmod 700 backup.sh
   ```

   If the repository becomes private, this address stops working: copy the file to the server in another way.
3. Create `/opt/imobflix-backup/backup.env` in a text editor, without quotes, then `chmod 600`:

   ```
   RESTIC_REPOSITORY=s3:https://<S3 address of the provider>/<bucket>
   RESTIC_PASSWORD=<openssl rand -hex 32>
   AWS_ACCESS_KEY_ID=<key of the bucket>
   AWS_SECRET_ACCESS_KEY=<secret of the bucket>
   KEEP_DAYS=
   RESEND_API_KEY=<key of Resend, see step 6>
   EMAIL_FROM=<the same as in the panel>
   ALERT_EMAIL=<a mailbox you read every day>
   ```

   `KEEP_DAYS` stays empty, which deletes nothing, until the decision below.
4. **Keep in the password manager**, never next to the copies: the whole `backup.env`, `AUTH_ENCRYPTION_KEY`, `RUSTFS_ACCESS_KEY` and `RUSTFS_SECRET_KEY`. **Without `RESTIC_PASSWORD` no copy can be opened, by anyone.** Without `AUTH_ENCRYPTION_KEY`, the encrypted data in the database cannot be read.
5. Prepare the storage and make the first copy. It must end with `backup finished`:

   ```
   cd /opt/imobflix-backup
   ./backup.sh init
   ./backup.sh
   ```

6. **The warnings by e-mail.** In Resend, create a key only for this, with **Sending access** and restricted to the domain of the e-mails. Never use a full-access key, nor the one Imobflix uses. An e-mail arrives when a backup fails: at once, or some 15 minutes later when the storage of the backup is not reached, because restic insists before it gives up (14.2 minutes in the rehearsal of 2026-12-25). A summary with the last seven copies arrives **every Monday**. To test the key, write a letter in the place of the number of `KEEP_DAYS` and run `./backup.sh`: it must refuse, and the e-mail must arrive. Then put it back. **Do this test every time `backup.env` changes:** with `ALERT_EMAIL`, `EMAIL_FROM` or `RESEND_API_KEY` misspelled the backup still runs, and a failure tells nobody. With `KEEP_DAYS` misspelled, the test does not refuse and the old copies never expire, with no warning.
7. Every day at 03:30, in the time of the server:

   ```
   echo '30 3 * * * root /opt/imobflix-backup/backup.sh >> /var/log/imobflix-backup.log 2>&1' > /etc/cron.d/imobflix-backup
   ```

8. The next day, see that the copy of the night is in `./backup.sh snapshots`. Then prove the key and test a restore, in the sections below.

While the files are copied, photos and uploads wait; the script releases them even when it fails. It needs free disk for one copy of everything, and deletes that copy at the end.

**Put in your calendar, every Monday: did the summary arrive, with today as the last date?** If not, the backup is not running: on the same day, read `/var/log/imobflix-backup.log`. Limit: when the backup does not even start, no e-mail warns, so it can take up to a week to notice. The summary comes from the server itself; the monthly restore on another machine ("Test a backup") is the check that does not depend on it.

Limits, if somebody takes over the server: they can **read** all the copies, because the password is there. They can also hide them, but not destroy them at once: you have 14 days to notice and bring them back with the key of the account.

**Before every update**, run `./backup.sh` once more.

## Restore

**If people used the system after the copy, and the current database can be read or a newer copy exists, follow `restore-after-changes.md` instead:** it keeps what must not go back. The steps below are for the other cases.

**If only the files were lost and the database is whole, do not bring back the files by themselves: stop and ask for help.** The copy may bring back files that were already erased.

**The commands below are for a copy of the script `backup.sh`. If the copy is of the service `imobflix-backup`,** start with "With a copy of the backup service", below: it stops the service, and gives the two commands that take the place of the ones of steps 1 and 6. All the others are the same.

**First empty `KEEP_DAYS` in `backup.env`, or the next run may delete the copy you need;** put the number back only after the restore is checked. Then, if the site still answers, run `./backup.sh` to keep the current state, and write down the ID of the copy you want, because `latest` is now the current state.

1. Get the copy. It needs free disk for one more copy of everything (`df -h /`). Take its ID from `./backup.sh snapshots`; to go back because of an update, it is the copy made **before** the update. Do not use `latest`: if you ran `./backup.sh` just now, it is the current state.

   ```
   cd /opt/imobflix-backup
   ./backup.sh restore <id> --target /work/restored
   cd restored
   ```

   On a new server, deploy once before going on, so that the roles `imobflix_owner` and `imobflix_app` exist.
2. Stop the API: `docker stop <api container>`. **It stays stopped until step 7.**
3. List the databases:

   ```
   docker exec <postgres container> psql -U imobflix -d postgres -l
   ```

   **If `imobflix_before` is already there, stop: a restore was started before.**

   - You are not sure: delete nothing, change nothing, and ask for help.
   - It did not finish: `imobflix_before` holds the real data. **Delete nothing.** Go back to what was there, with the items at the end of this step, and start again.
   - It finished, and the site has been working with the restored database since then: do its step 9 first.

   Put the current one aside. Nothing is deleted:

   ```
   docker exec <postgres container> psql -U imobflix -d postgres -v ON_ERROR_STOP=1 -c 'ALTER DATABASE imobflix RENAME TO imobflix_before'
   ```

   **If it fails, nothing changed:** some connection is still open. Close it and repeat; do not go on. To give up, start the API. Only after it answers `ALTER DATABASE`, restore:

   ```
   docker exec -i <postgres container> pg_restore -U imobflix -d postgres --create --exit-on-error < imobflix.dump
   ```

   **To go back to what was there,** list the databases again, with the first command of this step:

   - **`imobflix_before` is not on the list:** `imobflix` still is the current database. Run nothing here, only start the API.
   - Both are there: put the restored one aside, then do the next item.

     ```
     docker exec <postgres container> psql -U imobflix -d postgres -v ON_ERROR_STOP=1 -c "ALTER DATABASE imobflix RENAME TO imobflix_failed_$(date +%d_%H%M%S)"
     ```

   - Only `imobflix_before` is there: give it its name back, then start the API.

     ```
     docker exec <postgres container> psql -U imobflix -d postgres -v ON_ERROR_STOP=1 -c 'ALTER DATABASE imobflix_before RENAME TO imobflix'
     ```

4. **Hide who was erased and who left.** The copy brings back customers anonymized after it, people who left a team, old roles, properties that were removed or emptied with their owner, and who looked after each property of an agency then. This reads the right ones from the database put aside. The file has no names:

   ```
   docker exec <postgres container> psql -U imobflix -d imobflix_before -v ON_ERROR_STOP=1 -qAt \
     -c "DO 'BEGIN IF to_regclass(''properties.departure_packages'') IS NOT NULL THEN IF EXISTS (SELECT FROM properties.departure_packages) THEN RAISE EXCEPTION ''properties were copied for a broker who left: this restore cannot keep them yet''; END IF; END IF; END'" \
     -c "SELECT format('UPDATE customers.contacts SET deleted_at = now() WHERE id = %L AND deleted_at IS NULL RETURNING workspace_id, id;', c.id) FROM customers.contacts c WHERE c.anonymized_at IS NOT NULL AND NOT EXISTS (SELECT 1 FROM customers.departure_contacts l WHERE l.contact_id = coalesce(c.merged_into_id, c.id) AND l.original_erased_at IS NOT NULL AND l.contact_id NOT IN (SELECT contact_id FROM customers.broker_requests WHERE kind = 'erasure' AND answer IN ('done', 'expired') UNION ALL SELECT contact_id FROM customers.departure_requests WHERE kind = 'erasure' AND (answer IN ('done', 'expired') OR copy_erased_at IS NOT NULL)))" \
     -c "SELECT format('SELECT ''asked after the copy'', workspace_id, contact_id FROM customers.departure_contacts WHERE departure_id = %L AND contact_id = %L AND original_erased_at IS NOT NULL AND NOT EXISTS (SELECT FROM customers.departure_requests WHERE id = %L);', departure_id, contact_id, id) FROM customers.departure_requests r WHERE kind = 'erasure' AND block IS NULL AND document_id IS NULL AND erasure_request_id IS NULL AND answer IS DISTINCT FROM 'contested' AND NOT (answer IS NOT DISTINCT FROM 'expired' AND EXISTS (SELECT FROM customers.departure_packages k WHERE k.departure_id = r.departure_id AND k.contact_id = r.contact_id AND k.erased_at >= r.answered_at) AND NOT EXISTS (SELECT FROM customers.departure_requests o WHERE o.departure_id = r.departure_id AND o.contact_id = r.contact_id AND o.kind = 'erasure' AND o.block IS NULL AND o.document_id IS NULL AND o.answer = 'done') AND NOT EXISTS (SELECT FROM customers.erasure_requests yes JOIN customers.departures e ON e.workspace_id = yes.workspace_id AND e.member_id = yes.broker_member_id WHERE e.id = r.departure_id AND yes.contact_id = r.contact_id AND yes.agreed_at IS NOT NULL AND yes.status IN ('open', 'applied') AND yes.block IS NULL AND yes.document_id IS NULL))" \
     -c "SELECT format('SELECT ''passed on after the copy'', %L::uuid AS workspace_id, %L::uuid AS contact_id, coalesce(%L, ''open'') AS answer WHERE NOT EXISTS (SELECT FROM customers.broker_requests WHERE id = %L AND (answer = ''done'' OR %L IS DISTINCT FROM ''done''));', workspace_id, contact_id, answer, id, answer) FROM customers.broker_requests r WHERE kind = 'erasure' AND (answer IS NULL OR answer = 'refused' OR (answer = 'done' AND EXISTS (SELECT FROM customers.contacts c WHERE c.id = r.contact_id AND c.anonymized_at IS NULL)))" \
     -c "SELECT format('UPDATE auth.members SET deleted_at = now() WHERE id = %L AND deleted_at IS NULL;', id) FROM auth.members WHERE deleted_at IS NOT NULL" \
     -c "SELECT format('UPDATE auth.members SET role = %L, finance_granted = %L WHERE id = %L AND deleted_at IS NULL;', role, finance_granted, id) FROM auth.members WHERE deleted_at IS NULL" \
     -c "SELECT format('UPDATE properties.properties SET deleted_at = now(), removed_by_member_id = registered_by_member_id WHERE id = %L AND deleted_at IS NULL;', id) FROM properties.properties WHERE anonymized_at IS NOT NULL OR deleted_at IS NOT NULL" \
     -c "SELECT format('DELETE FROM properties.photos WHERE property_id = %L;', id) FROM properties.properties WHERE anonymized_at IS NOT NULL" \
     -c "SELECT format('UPDATE properties.properties SET belongs_to = %L, captor_member_id = CASE WHEN %L = ''captor'' THEN %L::uuid ELSE (SELECT id FROM auth.members WHERE id = %L) END WHERE id = %L;', belongs_to, belongs_to, captor_member_id, captor_member_id, id) FROM properties.properties WHERE belongs_to IS NOT NULL" \
     -c "SELECT format('UPDATE properties.side_requests SET status = %L, answered_at = %L, answered_by_member_id = %L WHERE id = %L AND status = ''open'';', status, answered_at, answered_by_member_id, id) FROM properties.side_requests WHERE status <> 'open'" \
     -c "SELECT format('SELECT CASE WHEN m.id IS NULL THEN ''broker not in the copy'' ELSE ''customer of somebody else'' END, p.workspace_id, p.id FROM properties.properties p LEFT JOIN auth.members m ON m.id = p.captor_member_id WHERE p.belongs_to = ''captor'' AND p.deleted_at IS NULL AND p.leaving_since IS NULL AND (m.id IS NULL OR EXISTS (SELECT FROM customers.contacts c WHERE c.deleted_at IS NULL AND c.owner_member_id IS DISTINCT FROM p.captor_member_id AND c.id IN (SELECT contact_id FROM properties.owners WHERE property_id = p.id UNION ALL SELECT s.contact_id FROM properties.authorization_signers s JOIN properties.authorizations a ON a.id = s.authorization_id WHERE a.property_id = p.id UNION ALL SELECT t.contact_id FROM properties.rental_parties t JOIN properties.rentals r ON r.id = t.rental_id WHERE r.property_id = p.id)));')" \
     -c "SELECT 'SELECT ''CHECKED'';'" > hide.sql &&
     docker exec -i <postgres container> psql -U imobflix -d imobflix -qAt -v ON_ERROR_STOP=1 --single-transaction < hide.sql
   ```

   **It must end with `CHECKED`. Without it, nothing was checked: do not go on.**

   **The five `-c` about properties are only for when both versions have what they read.** This must answer `t|t|t` twice. Without the first `t` in both, leave the five lines out; without the second, the one of the photos; without the third, the last three, which are about agencies:

   ```
   for database in imobflix_before imobflix; do docker exec <postgres container> psql -U imobflix -d $database -Atc "SELECT count(*) = 2, to_regclass('properties.photos') IS NOT NULL, to_regclass('properties.departure_properties') IS NOT NULL FROM information_schema.columns WHERE table_schema = 'properties' AND table_name = 'properties' AND column_name IN ('anonymized_at', 'removed_by_member_id')"; done
   ```

   The customers that had come back are shown with the account (`workspace_id`) and their `id`: keep this for step 8. Who left with a broker and whose copy the agency erased by the term, 30 days later, is not on it: nobody asked for that, and the routine does it again. **A line that starts with `asked after the copy`** is a customer whose copy the agency had already lost, and whose request to be erased was made after the backup: the request is lost, and what waits for the broker came back. Keep these apart: step 8 records the request again. **A line that starts with `passed on after the copy`** is a request to erase that a person who left recorded for a customer after the backup: it is lost too. The line ends with the answer it had: `open`, `refused`, or `done` when the agency had said yes and the customer was not erased yet. Keep these apart as well: step 8 records them again. One that the backup has goes on by itself, and is on the list only when the yes came after the backup. **A line that starts with `broker not in the copy` or `customer of somebody else`** has the account and the `id` of a property that belongs to a broker: keep these for step 8 too. **If it says that `departure_contacts`, `original_erased_at`, `broker_requests` or `departure_requests` does not exist,** the version in use is from before them: take `AND NOT EXISTS (…)` out of the first line, take out the whole lines of `asked after the copy` and `passed on after the copy`, and run both commands again. **With an `ERROR`, nothing was applied: do not open the site, ask for help.** With `properties were copied for a broker who left`, go back to what was there first, with the items at the end of step 3: a copy of a property may be the only one, or may already have arrived in the account of the broker, and neither this restore nor `restore-after-changes.md` keeps that yet. **On a new server, or if the old database cannot be read, the list is empty or missing:** ask every account who was erased and who left before opening. Ask every agency who left since the copy, before opening. If somebody did, ask for help.

   **Then, who left with a broker.** This shows what the copy does not know about departures. It also empties what waits for customers who, after the copy, were erased while they waited, or who arrived and were erased or removed in the individual account: they do not arrive again. Who was erased only because nobody answered keeps that answer: a property that they own alone still waits, because nobody said yes. It has no names either:

   ```
   docker exec -i <postgres container> psql -U imobflix -d imobflix_before -v ON_ERROR_STOP=1 -At > departures.sql <<'SQL' &&
   SELECT format('SELECT ''left after the copy'', %L, %L WHERE NOT EXISTS (SELECT FROM customers.departures WHERE id = %L);', workspace_id, id, id)
     FROM customers.departures;
   SELECT DISTINCT format('SELECT CASE WHEN l.left_at IS NULL THEN %L ELSE %L END AS shown, l.workspace_id, l.contact_id
       FROM customers.departure_contacts l JOIN customers.contacts c ON c.id = l.contact_id
      WHERE l.departure_id = %L AND l.contact_id = %L AND c.anonymized_at IS NULL;',
          asked.state || ', held in the copy', asked.state || ', ' || asked.how, asked.departure_id, asked.contact_id)
     FROM (SELECT CASE WHEN c.anonymized_at IS NULL THEN 'not erased yet' ELSE 'erased' END AS state, r.*
             FROM (SELECT 'passed on by the broker' AS how, departure_id, contact_id FROM customers.broker_requests
                    WHERE kind = 'erasure' AND answer IN ('done', 'expired')
                   UNION ALL
                   SELECT 'asked in the agency', departure_id, contact_id FROM customers.departure_requests
                    WHERE kind = 'erasure' AND block IS NULL AND document_id IS NULL AND (answer IN ('done', 'expired') OR copy_erased_at IS NOT NULL)) r
             JOIN customers.contacts c ON c.id = r.contact_id) asked
    WHERE asked.state = 'erased' OR asked.how = 'asked in the agency';
   SELECT format('INSERT INTO customers.departure_requests AS r (id, workspace_id, departure_id, contact_id, kind,
              recorded_by_member_id, recorded_by_user_id, created_at, answer_until, erasure_request_id, contested_before, answer, answered_at)
       SELECT %L::uuid, workspace_id, departure_id, contact_id, ''erasure'', %L::uuid, %L::uuid, %L::timestamptz, %L::date, %L::uuid, %L::boolean, ''expired'', now()
         FROM customers.departure_contacts WHERE departure_id = %L AND contact_id = %L
       ON CONFLICT (id) DO UPDATE SET answer = ''expired'', answered_at = now(), customer_name = NULL WHERE r.answer IS NULL;',
          id, recorded_by_member_id, recorded_by_user_id, created_at, answer_until, erasure_request_id, contested_before, departure_id, contact_id)
     FROM customers.departure_requests r
    WHERE kind = 'erasure' AND block IS NULL AND document_id IS NULL AND answer = 'expired'
      AND EXISTS (SELECT FROM customers.departure_packages k WHERE k.departure_id = r.departure_id AND k.contact_id = r.contact_id AND k.erased_at >= r.answered_at)
      AND NOT EXISTS (SELECT FROM customers.departure_requests o WHERE o.departure_id = r.departure_id AND o.contact_id = r.contact_id AND o.kind = 'erasure' AND o.block IS NULL AND o.document_id IS NULL AND o.answer = 'done')
      AND NOT EXISTS (SELECT FROM customers.erasure_requests yes JOIN customers.departures e ON e.workspace_id = yes.workspace_id AND e.member_id = yes.broker_member_id WHERE e.id = r.departure_id AND yes.contact_id = r.contact_id AND yes.agreed_at IS NOT NULL AND yes.status IN ('open', 'applied') AND yes.block IS NULL AND yes.document_id IS NULL);
   WITH gone AS (
       SELECT p.departure_id, p.contact_id, CASE WHEN kept.anonymized_at IS NULL THEN 'arrived_at' ELSE 'erased_at' END AS ending, false AS while_waiting
         FROM customers.arrivals a
         JOIN customers.departure_packages p ON p.id = a.package_id
         JOIN customers.contacts c ON c.id = a.contact_id
         JOIN customers.contacts kept ON kept.id = coalesce(c.merged_into_id, c.id)
        WHERE kept.anonymized_at IS NOT NULL OR kept.deleted_at IS NOT NULL
       UNION
       SELECT departure_id, contact_id, 'erased_at', true FROM customers.departure_packages WHERE erased_at IS NOT NULL)
   SELECT format(step.command, gone.departure_id, gone.contact_id, gone.ending, gone.while_waiting) FROM gone CROSS JOIN (VALUES
       (1, 'INSERT INTO customers.departure_packages AS p (id, workspace_id, departure_id, contact_id, checked_at, %3$I)
            SELECT gen_random_uuid(), workspace_id, departure_id, contact_id, now(), now() FROM customers.departure_contacts WHERE departure_id = %1$L AND contact_id = %2$L
            ON CONFLICT (departure_id, contact_id) DO UPDATE SET content = NULL, %3$I = now() WHERE p.content IS NOT NULL;'),
       (2, 'DELETE FROM customers.departure_package_fields f USING customers.departure_packages p
             WHERE p.departure_id = %1$L AND p.contact_id = %2$L AND p.content IS NULL AND f.package_id = p.id;'),
       (3, 'DELETE FROM customers.departure_package_files f USING customers.departure_packages p
             WHERE p.departure_id = %1$L AND p.contact_id = %2$L AND p.content IS NULL AND f.package_id = p.id;'),
       (4, 'DELETE FROM customers.departure_package_files f USING customers.departure_packages p, customers.contact_documents t
             WHERE %4$L::boolean AND p.departure_id = %1$L AND f.package_id = p.id AND t.id = f.document_id AND t.contact_id IS NULL
               AND t.deal_id IN (SELECT deal_id FROM customers.deal_parties WHERE contact_id = %2$L
                     UNION ALL SELECT v.deal_id FROM customers.activities v JOIN customers.contacts c ON c.id = v.contact_id
                                WHERE v.kind = ''party_removed'' AND (c.id = %2$L OR c.merged_into_id = %2$L));'),
       (5, 'WITH over AS (
                SELECT d.departure_id, d.deal_id FROM customers.departure_package_deals d WHERE d.departure_id = %1$L
                   AND d.deal_id IN (SELECT deal_id FROM customers.deal_parties WHERE contact_id = %2$L)
                   AND NOT EXISTS (SELECT FROM customers.departure_contacts l
                         JOIN customers.deal_parties t ON t.contact_id = l.contact_id AND t.deal_id = d.deal_id
                         JOIN customers.contacts c ON c.id = l.contact_id
                         LEFT JOIN customers.departure_packages k ON k.departure_id = l.departure_id AND k.contact_id = l.contact_id
                        WHERE l.departure_id = d.departure_id AND (k.content IS NOT NULL OR (k.id IS NULL AND c.anonymized_at IS NULL)))),
            emptied AS (
                UPDATE customers.departure_package_deals d SET content = NULL FROM over
                 WHERE d.departure_id = over.departure_id AND d.deal_id = over.deal_id AND d.arrived_as IS NOT NULL AND d.content IS NOT NULL)
            DELETE FROM customers.departure_package_deals d USING over
             WHERE d.departure_id = over.departure_id AND d.deal_id = over.deal_id AND d.arrived_as IS NULL;'),
       (6, 'DO $do$ BEGIN
                IF to_regclass(''customers.departure_referrals'') IS NOT NULL THEN
                    DELETE FROM customers.departure_referrals WHERE departure_id = %1$L AND %2$L IN (contact_id, referrer_id);
                END IF;
            END $do$;')
     ) step (position, command) ORDER BY step.position;
   SELECT 'SELECT ''CHECKED'';';
   SQL
     docker exec -i <postgres container> psql -U imobflix -d imobflix -qAt -v ON_ERROR_STOP=1 --single-transaction < departures.sql
   ```

   **It must end with `CHECKED`. Without it, nothing was checked: do not go on.** The one exception is an error of the first command saying that `customers.departures` does not exist: nobody left in the version in use, go on. If it is another table, ask for help.

   - **If there is any line `left after the copy`, stop, even with other lines, and do not open the site.** It has the account and the `id` of the departure. The copy does not know that this person left: going on, they lose the access, their customers stay with the agency and nothing arrives to them. Go back to what was there, with the items at the end of step 3, and use `restore-after-changes.md`, which keeps the departures. If that is not possible, ask for help.
   - **An error of the second command:** nothing was applied. The copy is from before a part that the version in use already used. Do the same as with `left after the copy`.
   - **The lines that start with `erased` or `not erased yet`** have the account and the `id` of a customer who left with a broker and asked to be erased: keep them for step 8. The first list shows the ones of `erased` too.
   - **Only `CHECKED`:** go on.

   Who was only **removed** in the individual account after the copy does not arrive again either, and this cannot be undone: tell that broker, if they ask.

   **The proof of who accepted the terms after the copy is only in the database put aside** (`auth.terms_acceptances`), and step 9 deletes it. Save it now:

   ```
   umask 077
   docker exec <postgres container> psql -v ON_ERROR_STOP=1 -U imobflix -d imobflix_before -c "COPY (SELECT a.user_id, u.email, a.version, a.accepted_at FROM auth.terms_acceptances a JOIN auth.users u ON u.id = a.user_id ORDER BY a.accepted_at) TO STDOUT WITH (FORMAT csv, HEADER)" > terms-acceptances-<date>.csv
   ```

   It holds personal data: encrypt it and keep it with the backups. If the table does not exist, the version in use is from before it and there is nothing to save. After the restore, whoever accepted a version later than the copy is asked again, and the new acceptance has the new date: the file is the only proof of the first one.
5. End the sessions and cancel the pending invitations, because old ones would work again:

   ```
   docker exec <postgres container> psql -U imobflix -d imobflix -v ON_ERROR_STOP=1 -c "UPDATE auth.sessions SET ended_at = now() WHERE ended_at IS NULL" -c "UPDATE auth.invitations SET deleted_at = now() WHERE accepted_at IS NULL AND deleted_at IS NULL"
   ```

   **Still with the site closed, cancel the open requests to erase and empty the chat:** run the command of "Requests to erase and the chat", below. After step 7 it is too late: the API could already erase a customer whose broker had contested, and whoever opens the site would see conversations that were erased.
   **Also before step 7, take everybody out of our team, and off the air again who our team refused or suspended:** "After a restore", in `platform-team.md`, and then "After a restore", in `creci-check.md`. The copy may give both back.
   **Also before step 7, close or erase again the accounts of the list of closed accounts,** which is kept outside the database: "After a restore", in `erase-account.md`. The copy may not know that they were closed, and their owners would have them open again.
   **In the same way, suspend or lift again the accounts of the list of suspended accounts:** "After a restore", in `suspend-account.md`.

   **Shut the catalogue, still before step 7, also when it is turned off.** The copy may show again who was taken out of "Quem vê", an offer that had left, or an address that was ended. Copy `docs/ops/catalogue-after-restore.sql` to the folder you are in. Then copy this line alone, press Enter, type the day and time of the copy, as `2027-01-15 03:00-03`, and press Enter:

   ```
   read -r COPY
   ```

   Now this one, changing only the name of the container:

   ```
   docker exec -i <postgres container> psql -qAt -v ON_ERROR_STOP=1 -v copy="$COPY" -U imobflix -d imobflix < catalogue-after-restore.sql
   ```

   **It must end with `CHECKED`. Without it, nothing was shut: do not open the site, and ask for help.** Above it is what changed: `offers that wait for their captor: 12, requests cancelled: 3, addresses ended: 1`, with other numbers, or `the copy is from before the catalogue: nothing to shut`. Running it again before the site opens does no harm. With `the API is connected`, the API is still up: stop it, as in step 2, and run it again. With `invalid input syntax` or `out of range`, the day and time were typed wrong: go back to `read -r COPY`.

   **Then apply the list of blocked accounts and the list of offers held:** "After a restore", in `catalogue-block.md` and in `catalogue-hold.md`. **If it said that the copy is from before the catalogue,** the lists wait for the tables: follow "When the copy is from before the catalogue", below, which starts before step 7.

   **Also before step 7, keep the addresses of the sites of the brokers:** "The addresses of the sites", below. After step 7 it is too late: somebody else could choose one, and a card of a broker would open the site of that person.
6. Files, **only if they were lost too**: otherwise this would bring back the ones of erased customers.

   ```
   docker stop <rustfs container>
   docker run --rm -i --network none -v <project>_rustfs-data-2:/data postgres:18.7 sh -c 'find /data -mindepth 1 -delete && tar x -C /data' < rustfs.tar
   ```

   **When the files were not lost, some may still be missing:** the ones of customers who left with a broker and that the system erased after the copy. Put them back now: "Files that left the bucket", below. After step 7 it is too late: the API erases what is left of them.

   **Decide now, before the Deploy, whether the restored database stays.** Less than an hour after it, the API erases for good the photos, files, signed authorizations and files of rentals of properties, the images of developments and floor plans, and the files of developments, sent after the copy, because nothing in the restored database points to them. Going back to `imobflix_before` later would show them without their content.

   **Whenever it stays, also when the files were replaced, make the photos again from their originals.** An account that changed its logo after the copy already erased the versions that the restored rows look for, and a copy made during a change of logo may lack some of them too. The photos say "Preparando…" meanwhile, one at a time, and an account whose logo of that day is missing has to send it again. In a copy from before the photos, it answers that `properties.photos` does not exist, and there is nothing to do:

   ```
   docker exec <postgres container> psql -U imobflix -d imobflix -c "UPDATE properties.photos SET status = 'preparing', version_widths = '{}', version_heights = '{}', versions_bytes = 6000000, attempts = 0, next_attempt_at = now() WHERE status = 'ready'"
   ```

   **Only if it stays, erase what nothing cleans.** An account that has neither a property nor a development in the restored database is not cleaned: if this step did not replace the files, delete its folders `photo-logos`, `property-photos`, `property-documents`, `property-authorizations`, `property-rentals` and `development-files` by hand. With a development and no property, **leave them alone:** they have the images and the files of the development, and the API cleans the six. A version from before the files of a development does not: then delete `property-documents`, `property-authorizations`, `property-rentals` and `development-files` there too. In an account without any customer there, not even a removed one, delete `contact-documents` and `erasure-requests` by hand, which has the written requests to erase.

7. **Going back because of an update? Before pressing Deploy, choose as the Git ref the commit that was on the air when the copy was made.** With the new one still chosen, the Deploy works, but the new version comes back with the old data and updates the database again: the previous version then refuses it, and this restore has to be done again. It is the commit that `next-deploy.md` has you write down before the update. **Never choose one from before `343ee25b`:** it would connect the former volumes again (`deploy.md`, section 7).

   **Leave `DEPARTURE_PACKAGES_ENABLED`, `DEPARTURE_ORIGINALS_TERM_ENABLED` and `DEPARTURE_WAIT_TERM_ENABLED` off until step 8 is done**, even if they were on: by every agency, and also by the individual accounts of the brokers. With the first, the API would deliver customers who were erased after the copy, or deliver again the ones already received, and end by the term a hold that somebody had already released or closed. With the second, the agency would lose its copy while what is outside was not checked again. With the third, an individual account created after the copy is lost, and the API would erase the documents of customers who wait for somebody who had already created it. As soon as it starts, the API also erases the files, of customers and of who waits after a departure, that no row of the restored database points to: decide before this whether to go back to `imobflix_before`. Press **Deploy**. It starts everything again, runs the missing migrations, and creates the API's bucket key again, removing old ones that came back with the files. Then do the checks of `deploy.md`, section 4. `DEPARTURES_ENABLED` stays as it was: access can always be ended, and the customers wait hidden.
8. The same day:
   - tell each account that had something in the catalogue that its offers are out until it confirms them, in "Meus no catálogo", and that whoever had a released address has to ask again. Nobody else can confirm them;
   - the owner or an administrator of each account shown in step 4 opens **Clientes removidos**, where they are the first ones, and anonymizes them again. For one that another person brought, the screen offers the request to erase instead: open it, and that person has the whole term again. The ones that step 4 also shows as `erased, asked in the agency` or `erased, passed on by the broker` are not there: see the items below. It also empties their properties, which came back hidden, and erases the authorizations that only they gave: a property of theirs shared with another owner stays. Do it before anything else: until then, a property shared with another owner still shows the name and WhatsApp of who was erased. One whom the 5 years of a closed deal or of a sale still keep is refused (409), and no routine tries again: the agency writes down the day and comes back then;
   - the lines have only the `id`. This shows who it is, on the screen only: do not save it. For a line `asked after the copy` it has no name any more, and the agency has to say who asked:

     ```
     docker exec <postgres container> psql -U imobflix -d imobflix -c "SELECT id, name, document FROM customers.contacts WHERE id IN ('<id>', '<id>')"
     ```

   - `erased, held in the copy`: the customer is in **Clientes removidos**. The owner or an administrator opens the request to erase again there, before turning `DEPARTURE_PACKAGES_ENABLED` on, and the broker who left has the whole term again. This customer had already been erased once. Write down the day of the first request, tell the person who left why it is asked again, and if they contest it, the agency decides knowing that. Until then the customer stays hidden. When nobody had answered the first request, it came back with that answer: the next run of the routine erases the customer from the agency, even with the deal that held them open again, so there may be nobody left to ask for. With `not erased yet, held in the copy` they are still in **Clientes**: the agency opens the request to erase again there;
   - `erased, asked in the agency` and `not erased yet, asked in the agency`: the owner or an administrator of the agency finds the customer in **Quem saiu**, by the whole CPF or CNPJ, and records the request to erase again. The broker is asked again and has the whole term. Do it before turning `DEPARTURE_PACKAGES_ENABLED` on. For one of `erased`: this customer had already been erased once. Write down the day of the first request, tell the person who left why it is asked again, and if they contest it, the agency decides knowing that. Until then the customer stays hidden. With a request already open, or one that ended because nobody answered, the search does not show the customer, and there is nothing to record;
   - `erased, passed on by the broker`: if the request is open again in the agency, the owner or an administrator says yes again. If it is not there, it was made after the copy: the person who left records it again, on the page of the departure, and the agency says yes again. Do it before turning `DEPARTURE_ORIGINALS_TERM_ENABLED` and `DEPARTURE_PACKAGES_ENABLED` on;
   - the owner or an administrator of the agency in each line `asked after the copy` finds the customer in **Quem saiu**, by the whole CPF or CNPJ, and records the request to erase again. Do it before turning `DEPARTURE_PACKAGES_ENABLED` on: otherwise the customer arrives to the broker, and nobody knows that they had asked. More than 90 days after the departure nobody is found: leave the three keys off and ask for help;
   - the person who left each agency in a line `passed on after the copy` records the request for that customer again, on the page of the departure, one the agency had refused is refused again, and to one that ends with `done` the agency says yes again. Ask the agency first: a yes about a held customer that it cancelled later is on the list too, and a yes has no way back. When that request is still in the list of the agency, only the yes is missing. Do it before turning `DEPARTURE_ORIGINALS_TERM_ENABLED` and `DEPARTURE_PACKAGES_ENABLED` on: after the term their search finds nobody, and the texts with no name may already have gone with another customer. If the departure itself was made after the copy, that person has no page any more: an owner or administrator of the agency finds the customer by the id of the line and decides the request in the customer's record. If the customer is not in the restored database either, there is nothing to erase;
   - ask each account to look for customers who were only removed after the copy, because they are visible again, and for removed properties too if step 4 had no line for them, to check its team and who sees each finance book, to invite again who was waiting, and tell everybody that an old password may be back;
   - whose each property of an agency is and who looks after it came from the database put aside, in step 4, and the site did not open before it. **If the old database could not be read,** both are as they were in the copy, and whoever looked after a property then reads its owner and exact address: tell each agency that has properties to check this before anything else in Imóveis;
   - tell each agency that has properties: one of the agency whose captor entered the team after the copy has nobody, and the owner or an administrator chooses again; who owns each property is as in the copy: correct it again; a request to change whose a property is that was made after the copy is lost, and is made again; and one that waited for a customer held by a deal, and left when that deal ended after the copy, waits again until the deal ends again;
   - `broker not in the copy`: the property belongs to a broker who entered the team after the copy and is not in it any more. Only the owner and the administrators see it. Tell the agency to invite the person again, with the same e-mail, and then follow "Give the property back to its broker", in `restore-after-changes.md`, before the day of step 9. If they do not come back, change nothing by hand, and ask for help;
   - `customer of somebody else`: the property belongs to the broker, but in the copy it has an owner, or somebody in its authorization or rental, whom that broker did not bring, and the broker reads who that is. The same day, the owner or an administrator opens the property and says who should not be there; the broker takes them out, or asks to hand the property to the agency, and the owner or an administrator accepts;
   - tell each account that has rentals that what was done to them after the copy is lost. A rental ended after it is **in force again**, and holds its people: end it again, with the same date, before anonymizing any of them (409 until then). An adjustment, a renewal and a correction are recorded again too. A rental removed as a mistake after the copy is back: remove it again. A rental registered after the copy is lost, and nothing holds the data of who was in it: **nobody anonymizes them** before it is registered again. The people of a contract are only in the database put aside. This lists **every** rental that was there, not only the lost ones: compare it with what the account sees now. On the screen only:

     ```
     docker exec <postgres container> psql -U imobflix -d imobflix_before -c "SELECT r.workspace_id AS account, r.id AS rental, r.property_id AS property, r.starts_on, r.ended_on, p.role, p.contact_id AS customer FROM properties.rentals r JOIN properties.rental_parties p ON p.rental_id = r.id ORDER BY 1, 2, 6"
     ```

     If the table does not exist, there was no rental;
   - tell the same accounts that the payments of the rentals recorded after the copy are lost: a month that was paid may show as late, and a transfer already made as still to be done. **Before charging a tenant or transferring to an owner, compare with the statement of the bank,** and record again what is missing. A record removed after the copy is back: remove it again. A control turned on after the copy is off again: turn it on before recording. This lists what was recorded, changed or removed since the day and time of the copy (`<copy>`, as `2027-01-15 03:00-03`). On the screen only:

     ```
     docker exec <postgres container> psql -U imobflix -d imobflix_before -c "SELECT workspace_id AS account, rental_id AS rental, to_char(month, 'YYYY-MM') AS month, kind, reason, happened_on, amount_cents, late_charges_cents, contact_id AS customer, created_at, removed_at FROM properties.rental_month_records WHERE greatest(created_at, removed_at) >= '<copy>' ORDER BY 1, 2, 3, 6" -c "SELECT workspace_id AS account, rental_id AS rental, to_char(month, 'YYYY-MM') AS month, kind, new_rent_cents, new_condominium_fee_cents, new_property_tax_cents, new_fee_cents, occurred_at FROM properties.rental_month_events WHERE occurred_at >= '<copy>' ORDER BY 1, 2, 3, 9"
     ```

     If the tables do not exist, no payment was recorded;
   - tell each account that has properties that the codes given after the copy will be given again, to other properties: an old message or ad with one of them may now point to the wrong one;
   - where `AD_TEXTS_ENABLED` is on, tell the same accounts that a text of an ad written or corrected after the copy is lost, and that one removed after it is back: remove it again;
   - tell each account that has developments that what was done to them after the copy is lost: **check every price list with the developer before offering anything,** because an old price may be in force again. A development or a floor plan removed after the copy is back: remove it again. An image or a file sent after the copy is lost, and one erased after it may come back: remove it. **Check every reservation of a unit with the developer too:** one made, renewed or released after the copy is as it was before, and a unit sold after it may show as available;
   - tell each account that a template of contract is as in the copy: one registered or changed after it is made again, and one removed after it is back: remove it again. The fees of the rentals answered after the copy wait for a review again, in Financeiro, and what they had put in a book is lost;
   - tell each account that has properties that the photos, files and authorizations sent after the copy are lost, and that one erased after it may come back, with its content if step 6 was done: remove it. An authorization ended or corrected after the copy is as it was before: end or correct it again;
   - tell each agency that who brought each customer is as in the copy: a broker may see again a customer who went to the agency or to another broker after it. The owner or an administrator opens the request to change who brought them again, the same day, and until it is accepted that broker sees the customer;
   - tell each agency that every request to erase a customer that was open is now cancelled, and that the ones made after the copy are lost: whoever asked asks again, the same day, and the broker gets the whole term again, also a broker who left;
   - the files of a departure made after the copy stay under its id, and no routine erases them: only if step 4 showed `left after the copy` and somebody helping decided to go on. Erase the folder of the `id` of each of those lines;
   - delete the open copy, which has who was erased: `rm -r /opt/imobflix-backup/restored`.
9. **Write down now the day to delete what was put aside,** at most 30 days ahead: it holds personal data. On that day, with everything checked, list the databases as in step 3, and repeat this for each `imobflix_failed_…` on the list, which can go sooner. **Never while a restore is unfinished: `imobflix_before` would be the only copy of the real data.**

   ```
   docker exec <postgres container> psql -U imobflix -d postgres -c 'DROP DATABASE imobflix_before'
   ```

### With a copy of the backup service

1. **Keep the current state, if the site still answers.** In EasyPanel, empty `BACKUP_KEEP_DAYS`, or that copy may delete the one you need, **and write down the day:** until the number is back, no old copy expires. Write a new word in `BACKUP_NOW`, press **Deploy**, and wait for the copy to end, with one of these:
   - `backup finished`, with that word: go on.
   - `ERRO: cópia incompleta`: go on too. The storage lost some files, but this copy has the whole database, so it keeps the current state.
   - `ERRO: cópia guardada, mas não conferida`: the copy was made, with the whole database, and nobody knows whether it misses files. Write another new word and press **Deploy** once more. If it says the same, go on.
   - `ERRO: a cópia de segurança não foi feita`: there is no copy of now. The reason is in the log: repair it and repeat, or ask for help. Go on without it only if the site no longer answers.
2. **Stop the service before anything else.** It would copy half a database, or hold the exchange. Empty `COMPOSE_PROFILES` in EasyPanel, **without pressing Deploy**, so that no Deploy of the restore starts it. This stops it, and keeps what opens the copies in a file that only root reads:

   ```
   umask 077 && mkdir -p /opt/imobflix-backup && cd /opt/imobflix-backup
   docker stop <backup container>
   docker inspect -f '{{range .Config.Env}}{{println .}}{{end}}' <backup container> | grep '^BACKUP_' > service.env
   docker tag "$(docker inspect -f '{{.Image}}' <backup container>)" imobflix-restore
   ```

   If the service had been turned off, its variables are empty: write the four of "Test a copy of the backup service" in `service.env`, from the password manager.

   On a new server there is no such container. Set `POSTGRES_BACKUP_PASSWORD` before the first Deploy, so that the role `imobflix_backup` exists, and leave `COMPOSE_PROFILES` empty. Then write `service.env` and build `imobflix-restore` as in "Test a copy of the backup service".
3. Choose the copy, by its ID and its day:

   ```
   docker run --rm --env-file service.env --network <project>_backup imobflix-restore python3 /opt/restore.py copies
   ```

   **Take one with the mark `complete`.** One with `incomplete` misses files, and one without either was not checked: with them, `get` ends with `ATENÇÃO`. `latest` may be one of these.

   **If the day you need has only one of these, it can be used:** its database is whole. `complete` first, then `incomplete`, and one without a mark last. The files that it misses are looked for in the other copies afterwards, in item 5.

   In the place of the first command of step 1 of "Restore", get it. It needs free disk for one more copy of everything. It ends with `cópia inteira`: anything else changed nothing, and is repeated.

   ```
   cd /opt/imobflix-backup
   docker run --rm --env-file service.env --network <project>_backup -v "$PWD:/work" -w /work -u 0 imobflix-restore python3 /opt/restore.py get <id>
   cd restored
   ```

   `imobflix.dump` is the database, and `files.tar` has the files, in the place of `rustfs.tar`. It leaves out the ones under `account-exports/`, which live for 24 hours; `rustfs.tar` has the ones of that moment.
4. **In step 6, only if the files were lost.** If the volume of the storage was lost or damaged too, first make it empty and new. **This erases every file that is still there:**

   ```
   docker stop <rustfs container>
   docker run --rm --network none -v <project>_rustfs-data-2:/data postgres:18.7 find /data -mindepth 1 -delete
   docker start <rustfs container> && docker start -a <rustfs key container>
   ```

   Then, with the storage running, put back every file that is missing. A file sent after the copy stays. If it stops, repeat it:

   ```
   docker inspect -f '{{range .Config.Env}}{{println .}}{{end}}' <api container> | grep '^S3_' |
     docker run --rm --env-file /dev/stdin --network <project>_backup -v "$PWD:/work" -w /work -u 0 imobflix-restore python3 /opt/restore.py put
   ```
5. **Turn the service on again only after the site was checked.** The restored database may be from before the role of the service, or not let it in: the first command creates it and lets it in, and changes nothing else.

   ```
   docker exec <postgres container> /docker-entrypoint-initdb.d/roles.sh
   rm /opt/imobflix-backup/service.env && docker rmi imobflix-restore
   ```

   Then write `backup` in `COMPOSE_PROFILES` and a new word in `BACKUP_NOW`, press **Deploy**, and wait for `backup finished`. Only then put `BACKUP_KEEP_DAYS` back. With `não conferida`, write another new word and press **Deploy** again.

   With `ERRO: cópia incompleta`, the restored database mentions files that somebody **erased** after the copy that you restored. **Put none back yet:** among them may be the documents of who asked to be erased. In this order:

   1. Repeat every erasure and removal of step 8 of "Restore", or of the lists of `restore-after-changes.md` if you followed that one. A request that still waits for an answer or for its term is not done yet: wait for it to end. Each day has its copy, `incomplete`, and its e-mail. **Wait at most 14 days from the day you wrote down,** because the old copies, which do not expire meanwhile, also have what people asked to erase, and a customer held by a closed deal may wait for years. After that, ask for help to take the files of these people out of the list and put the others back.
   2. Write another new word in `BACKUP_NOW`, press **Deploy**, and wait for the copy to end.
   3. If it still misses files, follow "Files that the storage lost", below, from item 2 on, with the list of **this** copy, never of one before it. In item 4, start with the copy that you restored, also when it is `incomplete`, and then the others.
   4. Tell each account of the list that a file removed after the copy is back, with its content, and has to be removed again. The log shows only the first 50 files: `cut -d/ -f1 restored/wanted.txt | sort -u`, in the folder of that part, shows all the accounts, by their ids. One that is not an account is the departure of a broker.

### Files that the storage lost

For the e-mail "Cópia incompleta: faltam arquivos", with the site on the air. The paths have only ids.

**After a restore, first do items 1 and 2 of the end of "With a copy of the backup service", above.** Files that somebody erased are missing too, and this would bring them back.

**All the commands are on the server, as root, in the same folder,** because the files go back through the network of the site. What is done in EasyPanel is in a browser. The service stays on. It needs free disk for two more copies of everything.

1. **Make a copy now, for a list of now.** With an older list, a file of somebody who was erased since then would come back. In EasyPanel, write a new word in `BACKUP_NOW`, press **Deploy**, and wait for the copy to end:
   - `ERRO: cópia incompleta`: go on, the same day.
   - `backup finished`: nothing is missing any more. Stop here.
   - `ERRO: cópia guardada, mas não conferida`: it has no list. Write another new word and press **Deploy** again. If it says the same, ask for help.
   - `ERRO: a cópia de segurança não foi feita`: there is no new list. The reason is in the log: repair it and repeat, or ask for help.
2. On the server, prepare the folder, and see the copies:

   ```
   umask 077 && mkdir -p /opt/imobflix-backup/lost && cd /opt/imobflix-backup/lost
   docker inspect -f '{{range .Config.Env}}{{println .}}{{end}}' <backup container> | grep '^BACKUP_' > service.env
   docker tag "$(docker inspect -f '{{.Image}}' <backup container>)" imobflix-restore
   docker run --rm --env-file service.env imobflix-restore python3 /opt/restore.py copies
   ```

3. Get the copy that you just made, the newest one, which is `incomplete`. It ends with `ATENÇÃO: faltam … arquivos`. **Keep its list with another name, once:**

   ```
   docker run --rm --env-file service.env -v "$PWD:/work" -w /work -u 0 imobflix-restore python3 /opt/restore.py get <newest id>
   cp restored/missing.txt restored/wanted.txt
   ```

   **From here on use only `wanted.txt`, never `missing.txt`.** Each `get` of a copy that misses files writes the list of **that** copy over `missing.txt`. A file that is in that copy is not on its list: it would not come back, and nothing would say so.
4. Get the last copy with the mark `complete`, and put back only the files of the list:

   ```
   docker run --rm --env-file service.env -v "$PWD:/work" -w /work -u 0 imobflix-restore python3 /opt/restore.py get <id>
   docker inspect -f '{{range .Config.Env}}{{println .}}{{end}}' <api container> | grep '^S3_' |
     docker run --rm --env-file /dev/stdin --network <project>_backup -v "$PWD/restored:/work" -w /work -u 0 imobflix-restore python3 /opt/restore.py put wanted.txt
   ```

   `não está na cópia` names what this copy does not have. **It is not lost yet:** a file sent after that copy may be in one of the days in between. Repeat the two commands of this item, with the same `wanted.txt`, for each copy between that one and the newest, also `incomplete` or without a mark. Without any `complete` copy, do it for all of them. Putting the same file back twice changes nothing. Stop when every file of the list came back in one of them.

   **If the day ends before this item is over, or somebody was erased meanwhile, make the list again from item 1 before the next `put`.**
5. **Only a file that every copy named with `não está na cópia` is lost.** With the ids of the log, tell the account which customer, property or development it is: they send it again and remove the old one. For `foto do perfil`, `carteira do CRECI` and `foto do corretor no site`, the broker sends the photo of the profile or of the card again; for the one of the site, they then press **Usar a nova** in the page of the site.
6. Write a new word in `BACKUP_NOW`, press **Deploy**, and wait for `backup finished`. While a lost file was not removed by the account, it is still `ERRO: cópia incompleta`, with only those. Then delete the folder and the image, it is personal data:

   ```
   cd / && rm -r /opt/imobflix-backup/lost && docker rmi imobflix-restore
   ```

### When the copy is from before the catalogue

The tables of the catalogue come only with the Deploy, and come empty: no offer, no request and **no block**. Whoever was blocked would be inside again. Nothing else changes in the restore:

1. Before the Deploy of step 7, take `CATALOGUE_ENABLED` out of EasyPanel, even if it was on. Without it the catalogue stays closed for everybody.
2. After that Deploy, apply the list of blocked accounts: "After a restore", in `catalogue-block.md`. Each one must end with `APPLIED`, but for the accounts that are not in the copy.
3. Only then put `CATALOGUE_ENABLED` back, if it was on, and press **Deploy** again.
4. The offers held do not exist any more. As each captor puts theirs in again, look for the properties of the list of offers held whose last step is `hold`, with the last command of `catalogue-hold.md`, and hold the new offer. Do it every day of the first week, and then once a week while there is one missing.

The same is done when a version without the catalogue was on the air and one that has it comes back.

### Files that left the bucket

A customer who leaves an agency with a broker has their files copied. When they arrive in the individual account the copy is erased, and 30 days after the departure the files of the agency are too. A database from before that points to files that are gone, and **the only ones left may be in the `rustfs.tar` of the same copy, or in its `files.tar` when it is of the backup service.** Take only these out of it: the whole of it would bring back the files of erased customers. Run steps 1 and 2 in the folder where that file is: `/opt/imobflix-backup/restored`, also after `restore-after-changes.md`.

1. Write the list, with no names. In a plain restore, from both databases:

   ```
   docker exec -i <postgres container> psql -v ON_ERROR_STOP=1 -U imobflix -d imobflix_before -At > files-to-put-back.txt <<'SQL'
   SELECT DISTINCT d.workspace_id || '/' || d.storage_key FROM customers.contact_documents d
     JOIN customers.departure_contacts l ON l.workspace_id = d.workspace_id AND d.deleted_at >= l.original_erased_at
    WHERE (l.contact_id IN (SELECT coalesce(c.merged_into_id, c.id) FROM customers.contacts c WHERE c.id = d.contact_id)
           OR (d.contact_id IS NULL AND d.deal_id IN (SELECT p.deal_id FROM customers.deal_parties p WHERE p.contact_id = l.contact_id)))
      AND l.contact_id NOT IN (SELECT contact_id FROM customers.broker_requests WHERE kind = 'erasure' AND answer IN ('done', 'expired')
            UNION ALL SELECT contact_id FROM customers.departure_requests WHERE kind = 'erasure' AND (answer IN ('done', 'expired') OR copy_erased_at IS NOT NULL));
   SQL
   docker exec -i <postgres container> psql -v ON_ERROR_STOP=1 -U imobflix -d imobflix -At >> files-to-put-back.txt <<'SQL'
   SELECT p.departure_id || '/' || f.storage_key FROM customers.departure_package_files f
     JOIN customers.departure_packages p ON p.id = f.package_id WHERE p.content IS NOT NULL AND f.storage_key IS NOT NULL;
   SQL
   ```

   A file with no customer named comes back too: that is why the lines `passed on after the copy` are recorded again before any of the keys goes on.

   After `restore-after-changes.md`, instead, from the `id` of each line `file of a customer who arrives again, to put back`:

   ```
   docker exec -i <postgres container> psql -v ON_ERROR_STOP=1 -U imobflix -d imobflix -At > files-to-put-back.txt <<'SQL'
   WITH listed (id) AS (VALUES ('<id>'::uuid), ('<id>'))
   SELECT p.departure_id || '/' || f.storage_key FROM customers.departure_package_files f
     JOIN customers.departure_packages p ON p.id = f.package_id WHERE f.id IN (SELECT id FROM listed)
   UNION ALL
   SELECT d.workspace_id || '/' || d.storage_key FROM customers.contact_documents d WHERE d.id IN (SELECT id FROM listed);
   SQL
   ```

   And from the `id` of each line `file of a property that arrives again, to put back`, into the same list:

   ```
   docker exec -i <postgres container> psql -v ON_ERROR_STOP=1 -U imobflix -d imobflix -At >> files-to-put-back.txt <<'SQL'
   WITH listed (id) AS (VALUES ('<id>'::uuid), ('<id>'))
   SELECT k.departure_id || '/' || f.storage_key FROM properties.departure_package_files f
     JOIN properties.departure_packages k ON k.id = f.package_id WHERE f.id IN (SELECT id FROM listed)
   UNION ALL
   SELECT p.workspace_id || '/property-photos/' || p.file_id || '/' || name FROM properties.photos p,
          unnest(ARRAY['original'] || ARRAY(SELECT width || CASE WHEN p.logo_version > 0 THEN '-' || p.logo_version ELSE '' END || '.webp'
                                               FROM unnest(p.version_widths) AS width)) AS name
    WHERE p.id IN (SELECT id FROM listed)
   UNION ALL
   SELECT workspace_id || '/' || storage_key FROM (
          SELECT id, workspace_id, storage_key FROM properties.documents
          UNION ALL SELECT id, workspace_id, storage_key FROM properties.authorizations
          UNION ALL SELECT id, workspace_id, storage_key FROM properties.rental_files) AS file WHERE id IN (SELECT id FROM listed);
   SQL
   ```

   If a table does not exist, nobody left by the version in use: skip this section. An empty list has nothing to put back: skip the next step, which would take **everything** out.
2. Take them out of the `rustfs.tar` of **the same copy** as the database, with the storage stopped:

   ```
   test -s files-to-put-back.txt && docker stop <rustfs container> &&
     docker run --rm -i --network none -v <project>_rustfs-data-2:/data postgres:18.7 \
       tar xv -C /data $(sed 's|^|./imobflix-private/|' files-to-put-back.txt) < rustfs.tar
   docker start <rustfs container>
   ```

   It shows each file it put back. `Not found in archive` names the ones that the copy does not have either: the others are back all the same. The package waits, and the operation gets an e-mail once a day about it: "A file that nobody can read", at the end of `restore-after-changes.md`.
   **With a copy of the backup service,** the storage stays running, and this puts the same files back. `não está na cópia` names the ones that the copy does not have:

   ```
   docker inspect -f '{{range .Config.Env}}{{println .}}{{end}}' <api container> | grep '^S3_' |
     docker run --rm --env-file /dev/stdin --network <project>_backup -v "$PWD:/work" -w /work -u 0 imobflix-restore python3 /opt/restore.py put files-to-put-back.txt
   ```
3. A customer whom somebody erased after the copy may have a file on either list, also one with no name of a deal they were in: anonymizing them again, in step 8, erases it.

Tried on 2026-12-24 with invented files, in the version of the storage used in production: a small file and a large one came back equal, and one that was not on the list did not.

### Requests to erase and the chat

**Before step 7, never after.** The copy brings back requests to erase a person as they were, without the answers given since, and the API would erase a customer whose broker had contested. It also brings back conversations that people erased, and the chat turned on in accounts that had turned it off. This cancels every open request to erase, also on the page of a broker who left, gives 10 new days to the ones the agency recorded after a departure, ends the decisions to go on without a file (one undone since the copy would come back, so they are decided again), turns the site of every broker off, because one turned off since the copy would come back, empties the conversations and turns the chat off in every account. It does nothing in a version without them:

```
docker exec -i <postgres container> psql -v ON_ERROR_STOP=1 -U imobflix -d imobflix <<'SQL'
DO $$ BEGIN
    IF to_regclass('customers.erasure_requests') IS NOT NULL THEN
        UPDATE customers.erasure_requests SET status = 'cancelled', closed_at = now(),
               attachment_key = NULL, attachment_sha256 = NULL, attached_at = NULL,
               attached_by_member_id = NULL WHERE status = 'open';
    END IF;
    IF to_regclass('customers.confirmed_erasures') IS NOT NULL THEN
        DELETE FROM customers.confirmed_erasures;
    END IF;
    IF to_regclass('customers.departure_requests') IS NOT NULL THEN
        UPDATE customers.departure_requests r SET answer = 'cancelled', answered_at = now(), customer_name = NULL
         WHERE erasure_request_id IS NOT NULL AND (answer IS NULL OR (answer = 'done' AND NOT EXISTS (
               SELECT 1 FROM customers.departure_contacts l WHERE l.departure_id = r.departure_id
                  AND l.contact_id = r.contact_id AND l.left_at IS NOT NULL)));
        UPDATE customers.departure_requests SET answer_until = current_date + 10, answer_at_most = NULL,
               told_at = NULL, next_tell_at = NULL, tell_attempts = 0
         WHERE kind = 'erasure' AND erasure_request_id IS NULL AND answer IS NULL;
    END IF;
    IF to_regclass('customers.departure_losses') IS NOT NULL THEN
        UPDATE customers.departure_losses SET ended_at = now() WHERE ended_at IS NULL;
    END IF;
    IF to_regclass('properties.departure_losses') IS NOT NULL THEN
        UPDATE properties.departure_losses SET ended_at = now() WHERE ended_at IS NULL;
    END IF;
    IF to_regclass('sites.sites') IS NOT NULL THEN
        UPDATE sites.sites SET is_on = false, turned_on_at = NULL, off_reason = 'restore', version = version + 1 WHERE is_on;
    END IF;
    IF to_regclass('assistant.conversations') IS NOT NULL THEN
        DELETE FROM assistant.conversations;
        INSERT INTO assistant.account_choices (id, workspace_id, member_id, enabled, text_version, chosen_at)
        SELECT gen_random_uuid(), workspace_id, member_id, false, text_version, now()
          FROM (SELECT DISTINCT ON (workspace_id) * FROM assistant.account_choices
                 ORDER BY workspace_id, chosen_at DESC, id DESC) latest WHERE enabled;
    END IF;
END $$;
SQL
```

It must answer `DO`. With an `ERROR`, nothing was applied: do not open the site, ask for help.

**The same day, write to every broker who left and has a request asked again,** even if they had already answered: the answer given after the backup is lost, and without a new one the data is erased. The command lists them, with the day. Before a version with `customers.departure_requests`, skip it.

```
docker exec -i <postgres container> psql -U imobflix -d imobflix <<'SQL'
SELECT DISTINCT u.email, r.answer_until AS until FROM customers.departure_requests r
  JOIN customers.departures d ON d.id = r.departure_id JOIN auth.users u ON u.id = d.user_id
 WHERE r.kind = 'erasure' AND r.erasure_request_id IS NULL AND r.answer IS NULL ORDER BY u.email;
SQL
```

> Voltamos o sistema para uma cópia. Se você já respondeu a um pedido, responda de novo até {data}; sem resposta, os dados são apagados quando nada mais obrigar a guardá-los.

**What a person who left recorded for a customer after the backup is lost, and a yes about a held customer no longer erases:** ask the agency to answer again, and the person who left to record it again. The command lists what the agency had agreed to erase and is still stored; one kept by a closed deal, and one the agency agreed to and cancelled later, are on it too. Before a version with `customers.broker_requests`, skip it.

```
docker exec -i <postgres container> psql -U imobflix -d imobflix <<'SQL'
SELECT w.name AS agency, u.email AS who_left, b.contact_id, b.answered_at FROM customers.broker_requests b
  JOIN customers.contacts c ON c.workspace_id = b.workspace_id AND c.id = b.contact_id
  JOIN customers.departures d ON d.id = b.departure_id JOIN auth.users u ON u.id = d.user_id
  JOIN auth.workspaces w ON w.id = b.workspace_id
 WHERE b.kind = 'erasure' AND b.answer = 'done' AND NOT b.waits_for_copy AND c.anonymized_at IS NULL
 ORDER BY w.name, b.answered_at;
SQL
```

Then follow "The chat with Claude after a restore", also before step 7. Each owner turns the chat on again in Configurações, and each broker turns their site on again after seeing which properties are on it: one taken off since the copy is there again.

### The addresses of the sites

**Before step 7, never after.** An address that a broker chose after the copy is not in it, and the restored system would give it to whoever asks. This takes every address from the database put aside: the ones in use, the ones already changed for another and the ones that nobody may choose. The account that had an address has it again: beside the one of the copy, or in a site that starts off and empty, if the site was made after the copy. In the folder of step 1, in `bash`:

```
docker exec -i <postgres container> psql -U imobflix -d imobflix_before -v ON_ERROR_STOP=1 -qAt > site-addresses.sql <<'SQL' &&
SELECT format('INSERT INTO sites.sites (id, workspace_id, user_id, is_on, accent, off_reason, version, created_at, updated_at)
    SELECT %L, id, %L, false, %L, ''restore'', 1, %L, now() FROM auth.workspaces WHERE id = %L ON CONFLICT (workspace_id) DO NOTHING;',
       id, user_id, accent, created_at, workspace_id)
  FROM sites.sites;
SELECT format('INSERT INTO sites.addresses (address, site_id, workspace_id, is_current, created_at)
    SELECT %L, id, workspace_id, %L AND NOT EXISTS (SELECT FROM sites.addresses a WHERE a.site_id = s.id AND a.is_current), %L
      FROM sites.sites s WHERE workspace_id = %L ON CONFLICT DO NOTHING;', address, is_current, created_at, workspace_id)
  FROM sites.addresses;
SELECT format('INSERT INTO sites.retired_addresses VALUES (%L, %L) ON CONFLICT DO NOTHING;', address_hash, retired_at)
  FROM sites.retired_addresses;
SELECT format('SELECT ''address of a lost account'' WHERE NOT EXISTS (SELECT FROM sites.addresses WHERE address = %L);', address)
  FROM sites.addresses;
SELECT 'SELECT ''CHECKED'';';
SQL
  docker exec -i <postgres container> psql -U imobflix -d imobflix -qAt -v ON_ERROR_STOP=1 --single-transaction < site-addresses.sql
```

**It must end with `CHECKED`. Without it, nothing was applied: do not go on.** It may be run again.

- **The first command says that `sites.sites` does not exist:** the version in use had no sites, and there is nothing to keep. Go on.
- **The second command says so:** the copy is from before the sites. Run `docker start -a <migrate container>`, which creates the tables and must end without an error, and then all of this again.
- **There is a line `address of a lost account`:** that account was created after the copy, and is lost. Reserve its addresses, so that nobody chooses them. With the containers of `imobflix-api` and `imobflix-migrate`, which are stopped (`docker ps -a`):

  **First see that the version on the air knows the command.** This must answer `YES`. Without it, do not run the next one, which would start one more API: ask for help.

  ```
  docker cp <api container>:/usr/local/bin/app - | grep -qa reserve-site-addresses && echo YES
  ```

  ```
  docker exec <postgres container> psql -U imobflix -d imobflix_before -Atc 'SELECT address FROM sites.addresses' | docker run --rm -i --network <project>_default --env-file <(docker inspect <api container> <migrate container> --format '{{range .Config.Env}}{{println .}}{{end}}') $(docker inspect <api container> --format '{{.Image}}') reserve-site-addresses
  ```

  It shows no password, and must end with `RESERVED` and a number of 1 or more, or 0 when it is run again. **If it does not end by itself in a few minutes, press Ctrl-C** and see that `docker ps` shows no container beside the ones of before; stop the one that it shows. Then do not go on: ask for help. With `nothing changed` or any other error, do not open the site: ask for help. **From here on nobody can choose these addresses, not even the broker who had them,** who signs up again and chooses another one.

**If the database in use was lost or cannot be read, nobody has this list, and the addresses chosen after the copy are free.** Before step 7, write down what `BROKER_SITES_ENABLED` is in EasyPanel, or that it is not there, and set it to `false`: with `false`, no site opens and nobody chooses an address. **Do not only take it out:** the sites come on by themselves, so that turns them on. Emptying `BROKER_SITES_WORKSPACES` does not stop them either. **It only goes back to what it was after somebody checked the addresses:** write to every broker who had a site and ask for the address on their cards, and compare each one with the list below. Give it to the last command above, in place of the one that reads `imobflix_before`: `printf '%s\n' '<address>' '<address>'`, with every address that is not on the list. The brokers who had them choose others.

**Asking does not reach every address.** A broker may not answer, and an account created after the copy was lost with everything that said it existed: nobody knows whom to ask, nor that it had a site. An address that nobody told stays free, and whoever chooses it receives who opens the card of the other broker.

- Write down, outside the database, who answered and who did not, and write again to the ones who did not.
- While an answer is missing, `BROKER_SITES_ENABLED` stays `false`. **Turning it on with somebody who did not answer is a decision of Luan,** and of nobody else: tell him who they are, and that the accounts lost after the copy cannot be asked.

```
docker exec <postgres container> psql -U imobflix -d imobflix -c 'SELECT address, workspace_id AS account, is_current FROM sites.addresses ORDER BY 1'
```

## How long to keep the copies

**Not decided. This is a proposal: Luan decides, with the lawyer. Until then no copy in the bucket is deleted.** Prices read on 2026-12-23.

**Proposal: 30 days in total, for the database and the files together, with no monthly or yearly copy: `KEEP_DAYS=16`, plus the 14 days that B2 keeps what was deleted.** An anonymized person stays in every copy made before the erasure, so the total is also how long they can still come back. Thirty days leaves time to notice a mistake; older copies are of little use to go back to, because everything since would be lost.

**Space hardly matters in this choice,** because what did not change is stored once. With 5 GB of files and 100 MB new a day, which is a guess:

| In total | `KEEP_DAYS` + 14 | Space | Backblaze B2, per month |
|---|---|---|---|
| 21 days | 7 | 7.1 GB | free |
| **30 days** | **16** | **8 GB** | **free** |
| 90 days | 76 | 14 GB | US$ 0.03 |

The first 10 GB are free; then US$ 0.00695 per GB in [B2](https://www.backblaze.com/cloud-storage/pricing), without taxes. `./backup.sh stats --mode raw-data` shows the size of the copies that are listed. B2 applies its rule once a day, so count one or two days more.

For the lawyer:

- Are 30 days in total acceptable between erasing a person and the last copy with them expiring, and what do we tell who asked (LGPD, articles 16 and 18, VI)?
- Does anything have to be kept longer? If so, it should be kept on its own, not as old backups of everybody.
- Is a provider outside Brazil acceptable (article 33)?

After the decision, write the number in `KEEP_DAYS`: 16, not 30. The script refuses less than 7. The next backup already deletes what is older. The days count back from the newest copy: if the backup stops, the old ones do not expire, **but the next run deletes them**. After a stop, empty `KEEP_DAYS` until a new copy is tested.

### Delete one copy by hand

Count on it not coming back. Delete by date, never to take one person out: a copy cannot be edited, and the others would still have them.

1. **Is there a reason to keep it?** An incident being looked into, a restore in progress, a dispute or an order from an authority. If so, do not delete; empty `KEEP_DAYS` too, and ask the lawyer.
2. **Is there a newer good one,** from a backup that you have already restored? Never delete the only copy that passed.
3. Find the ID by the date, look at what would go, then delete it:

   ```
   ./backup.sh snapshots
   ./backup.sh forget <id> --prune --max-unused 0 --dry-run
   ./backup.sh forget <id> --prune --max-unused 0
   ```

   Without `--prune --max-unused 0`, the copy leaves the list but its data stays in the bucket. B2 still keeps it hidden for 14 days; only the key of the account, in the panel, deletes it before that.
4. Look for the same copy in `restored` folders on the server, on your computer and in its trash.
5. Write down the date of the copy, the day it was deleted and why. No name of any customer.

## Prove the key (once, with Luan)

**Not proven yet: it needs an account in B2, which is Luan's.** Do it in a test bucket, with invented data, before real data. Create the bucket and the first key as in "Turn it on", and a folder on your computer with `backup.sh` and a `backup.env` for that bucket.

1. Two copies, then delete one and mark the other, as the backup service does. No command may answer with an error, and the last one shows **one** copy, with the mark `complete`:

   ```
   ./backup.sh init
   ./backup.sh backup /work/backup.sh
   date > new.txt && ./backup.sh backup /work/new.txt
   ./backup.sh forget latest --prune --max-unused 0
   ./backup.sh tag --add complete latest
   ./backup.sh check
   ./backup.sh snapshots
   ```

2. With the key of the account, `b2 ls --recursive --versions b2://<bucket>` shows what was deleted, still there and hidden: under `snapshots/`, two hidden files, the copy that was deleted and the one that was marked, because the mark writes it again with another ID.
3. With the key of the server, `b2 rm --recursive --versions b2://<bucket>` **must be refused**, and the list of step 2 stays the same. So must changing the 14 days:

   ```
   b2 bucket update --lifecycle-rule '{"fileNamePrefix": "", "daysFromHidingToDeleting": 1}' <bucket>
   ```

4. Back with the key of the account, `b2 file unhide` brings back one hidden file. End with `b2 account clear`.

If step 1 fails, try restic's own B2 access: `RESTIC_REPOSITORY=b2:<bucket>`, with `B2_ACCOUNT_ID` and `B2_ACCOUNT_KEY` in the place of the two `AWS_` ones. If step 3 deletes something, stop and ask for help.

### The chat with Claude after a restore

The backup brings back an old record of what the chat spent, or none, so the ceilings would allow spending again. Before the API starts:

1. Remove `ANTHROPIC_API_KEY` from the API in EasyPanel. The chat starts off.
2. In the Anthropic Console, see what this month already cost.
3. Put in `ASSISTANT_MONTHLY_BUDGET_USD` only what is left, in whole dollars, and the key back. With nothing left, leave the key out until the month turns.
4. When the month turns, put the usual value back.

## Test a backup

Do it once before real users, then every month, so that a tested copy is always within the 30 days. Use a machine that is not the server, with only Docker, an encrypted disk, `backup.sh` and a `backup.env` (`chmod 600`) in a new folder made with `mkdir -m 700`. That `backup.env` has only the first four lines, with the **read-only key** (`imobflix-restore`). Nothing here changes production or the copies.

```
./backup.sh restore latest --no-lock --target /work/restored
cd restored
```

Create `rustfs.env` in a text editor, so that the keys do not stay in the terminal history, with the two production values: `RUSTFS_ACCESS_KEY=…` and `RUSTFS_SECRET_KEY=…`.

```
docker run -d --name restore-pg -e POSTGRES_USER=imobflix -e POSTGRES_PASSWORD=test -e POSTGRES_DB=postgres postgres:18.7
docker exec restore-pg sh -c 'until pg_isready -q -h 127.0.0.1; do sleep 1; done'
docker exec restore-pg psql -U imobflix -d postgres -c 'CREATE ROLE imobflix_owner' -c 'CREATE ROLE imobflix_app' -c 'CREATE ROLE imobflix_backup'
docker exec -i restore-pg pg_restore -U imobflix -d postgres --create --exit-on-error < imobflix.dump
docker exec restore-pg psql -U imobflix -c "SELECT (SELECT count(*) FROM auth.users) AS users, (SELECT count(*) FROM audit.records) AS audit, (SELECT max(occurred_at) FROM audit.records) AS last_audit, (SELECT count(*) FROM auth.broker_profiles WHERE photo_key IS NOT NULL) AS photos"

docker volume create restore-files
docker run --rm -i -v restore-files:/data postgres:18.7 tar x -C /data < rustfs.tar
docker run -d --name restore-rustfs --env-file rustfs.env -v restore-files:/data rustfs/rustfs:1.0.7
docker exec restore-rustfs sh -c 'until curl -fsS http://localhost:9000/health/ready; do sleep 1; done'
docker exec restore-rustfs sh -c 'encode() { jq -rn --arg value "$1" "\$value | @uri"; }; RC_CONFIG_DIR=/tmp RC_HOST_r="http://$(encode "$RUSTFS_ACCESS_KEY"):$(encode "$RUSTFS_SECRET_KEY")@localhost:9000" rc object list --recursive r/imobflix-private/'
```

It passes when the counts and the last date match production at the time of the backup, and the photos in the table are in the list. Open one of them: replace `list --recursive r/imobflix-private/` with `show r/imobflix-private/<name>` and send the output to a file.

Delete the copies afterwards, they are personal data:

```
docker rm -fv restore-pg restore-rustfs
docker volume rm restore-files
rm imobflix.dump rustfs.tar rustfs.env ../backup.env
```

### Test a copy of the backup service

On the same kind of machine, in a new folder made with `mkdir -m 700`. In a text editor, create `service.env` (`chmod 600`) with four lines: `BACKUP_REPOSITORY=…` and `BACKUP_PASSWORD=…` as in EasyPanel, and `BACKUP_KEY_ID=…` and `BACKUP_KEY_SECRET=…` with the **read-only key**. No key of production is needed. `<commit>` is the whole hash of the commit on the air:

```
docker build -t imobflix-restore "https://github.com/LvDias/imobflix.git#<commit>:deploy/backup"
docker run --rm --env-file service.env imobflix-restore python3 /opt/restore.py copies
```

```
docker run --rm --env-file service.env -v "$PWD:/work" -w /work -u 0 imobflix-restore python3 /opt/restore.py get latest
docker run -d --name restore-pg -e POSTGRES_USER=imobflix -e POSTGRES_PASSWORD=test -e POSTGRES_DB=postgres postgres:18.7
docker exec restore-pg sh -c 'until pg_isready -q -h 127.0.0.1; do sleep 1; done'
docker exec restore-pg psql -U imobflix -d postgres -c 'CREATE ROLE imobflix_owner' -c 'CREATE ROLE imobflix_app' -c 'CREATE ROLE imobflix_backup'
docker exec -i restore-pg pg_restore -U imobflix -d postgres --create --exit-on-error < restored/imobflix.dump
docker exec restore-pg psql -U imobflix -c "SELECT (SELECT count(*) FROM auth.users) AS users, (SELECT count(*) FROM audit.records) AS audit, (SELECT max(occurred_at) FROM audit.records) AS last_audit" -c "SELECT photo_workspace_id || '/' || photo_key AS photo FROM auth.broker_profiles WHERE photo_key IS NOT NULL"
```

It passes when the counts and the last date match production at the time of the copy, `cópia inteira` says the same number of files as `arquivos copiados` in the log of that copy, and one of the photos listed opens:

```
tar xOf restored/files.tar '<photo>' > photo
```

Delete everything afterwards, it is personal data:

```
docker rm -fv restore-pg
docker rmi imobflix-restore
rm -r restored photo service.env
```
