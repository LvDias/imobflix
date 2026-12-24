# Backup and restore

For Luan. The commands run on the server. `<project>` is the Compose project EasyPanel created: `docker ps` shows the container names and `docker volume ls` the volumes.

The two backups go together: the database holds the file names, the bucket holds the files. Take them one right after the other, the database first.

Evolution's database and files are **not** in this backup. If the server is lost, create the WhatsApp instance again (`deploy.md`, section 3); in `baileys` mode, scan the QR code again.

## Back up (daily)

```
docker exec <postgres container> pg_dump -U imobflix -Fc imobflix > imobflix.dump
docker pause <rustfs container>
docker run --rm --network none -v <project>_rustfs-data:/data:ro postgres:18.7 tar cz -C /data . > rustfs.tgz
docker unpause <rustfs container>
```

The pause keeps files from changing halfway through the copy. Photos and uploads wait meanwhile. **Always run `unpause`, even when the copy fails.**

Then encrypt both files before they leave the server, because they hold personal data, and copy them somewhere else. Keep with them, in the password manager and never next to the files:

- `AUTH_ENCRYPTION_KEY`: without it, the encrypted data in the dump cannot be read;
- `RUSTFS_ACCESS_KEY` and `RUSTFS_SECRET_KEY`.

## Restore

**This replaces what is there now. Back up the current state first, in another folder:** the files have the same names, so in the same folder they would overwrite the backup you are about to restore.

Stop the API: `docker stop <api container>`.

**The proof of who accepted the terms after the backup is lost with the rest** (`auth.terms_acceptances`). Save it from the current database before restoring:

```
umask 077
docker exec <postgres container> psql -v ON_ERROR_STOP=1 -U imobflix -d imobflix -c "COPY (SELECT a.user_id, u.email, a.version, a.accepted_at FROM auth.terms_acceptances a JOIN auth.users u ON u.id = a.user_id ORDER BY a.accepted_at) TO STDOUT WITH (FORMAT csv, HEADER)" > terms-acceptances-<date>.csv
```

It holds personal data: encrypt it and keep it with the backups. If the table does not exist, the version in use is from before it and there is nothing to save. After the restore, whoever accepted a version later than the backup is asked again, and the new acceptance has the new date: the file is the only proof of the first one.

Database, which is dropped and created again from the dump:

```
docker exec -i <postgres container> pg_restore -U imobflix -d postgres --clean --if-exists --create --exit-on-error < imobflix.dump
```

On a new server, deploy once before this, so that the roles `imobflix_owner` and `imobflix_app` exist.

Files, with RustFS stopped:

```
docker stop <rustfs container>
docker run --rm -i --network none -v <project>_rustfs-data:/data postgres:18.7 sh -c 'find /data -mindepth 1 -delete && tar xz -C /data' < rustfs.tgz
```

Press **Deploy**. It starts everything again, runs the missing migrations, and creates the API's bucket key again, removing old ones that came back with the files. Then do the checks of `deploy.md`, section 4.

## Test a backup

Do it once before real users, then every few months, on a machine that is not the server. It needs only Docker and the two files, decrypted, in the current folder. Nothing here touches production.

Create `rustfs.env` in a text editor, so that the keys do not stay in the terminal history, with the two production values: `RUSTFS_ACCESS_KEY=…` and `RUSTFS_SECRET_KEY=…`.

```
docker run -d --name restore-pg -e POSTGRES_USER=imobflix -e POSTGRES_PASSWORD=test postgres:18.7
docker exec restore-pg sh -c 'until pg_isready -q -h 127.0.0.1; do sleep 1; done'
docker exec restore-pg psql -U imobflix -c 'CREATE ROLE imobflix_owner' -c 'CREATE ROLE imobflix_app'
docker exec -i restore-pg pg_restore -U imobflix -d postgres --clean --if-exists --create --exit-on-error < imobflix.dump
docker exec restore-pg psql -U imobflix -c "SELECT (SELECT count(*) FROM auth.users) AS users, (SELECT count(*) FROM audit.records) AS audit, (SELECT max(occurred_at) FROM audit.records) AS last_audit, (SELECT count(*) FROM auth.broker_profiles WHERE photo_key IS NOT NULL) AS photos"

docker volume create restore-files
docker run --rm -i -v restore-files:/data postgres:18.7 tar xz -C /data < rustfs.tgz
docker run -d --name restore-rustfs --env-file rustfs.env -v restore-files:/data rustfs/rustfs:1.0.7
docker exec restore-rustfs sh -c 'until curl -fsS http://localhost:9000/health/ready; do sleep 1; done'
docker exec restore-rustfs sh -c 'RC_CONFIG_DIR=/tmp RC_HOST_r="http://$RUSTFS_ACCESS_KEY:$RUSTFS_SECRET_KEY@localhost:9000" rc object list --recursive r/imobflix-private/'
```

It passes when the counts and the last date match production at the time of the backup, and the photos in the table are in the list. Open one of them: replace `list --recursive r/imobflix-private/` with `show r/imobflix-private/<name>` and send the output to a file.

Delete the copies afterwards, they are personal data:

```
docker rm -fv restore-pg restore-rustfs
docker volume rm restore-files
rm imobflix.dump rustfs.tgz rustfs.env
```
