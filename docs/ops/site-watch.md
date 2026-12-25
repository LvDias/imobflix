# Warning when the site is down

`.github/workflows/site-watch.yml` asks the site from GitHub, outside the server, every 15 minutes. Three failures in a row, one minute apart, fail the run, and GitHub sends an e-mail. It costs nothing in a public repository and needs no other account.

## Turn it on (once, with the site on the air and this file on `main`)

1. GitHub, **Settings > Secrets and variables > Actions > New repository secret**: name `SITE_ORIGIN`, value `https://app.example.com`, without a final slash. **A secret, not a variable:** the logs of this repository are public, and a variable is printed in them.
2. GitHub, your photo **> Settings > Notifications > Actions**: e-mail on, only for failed workflows. The e-mail goes to who last changed the `cron` line.
3. **Actions > Is the site up > Run workflow.** It must be green and show `/api/health 200` and `/entrar 200`. With the yellow warning `SITE_ORIGIN is not set`, nobody is watching.
4. **The next hour, see that it also starts by itself:** in the list of runs, one that says **Scheduled**. GitHub only follows the schedule of `main`, and may take a while to start with a new one. A green run started by hand proves the site, not the schedule.
5. Prove the e-mail: change the secret to `https://app.example.com/wrong`, run it, wait for the e-mail (about 2 minutes) and put the right value back.

## What it checks

| Address | What a good answer proves |
|---|---|
| `/api/health` | DNS, certificate, proxy, API, and a query in the database |
| `/entrar` | the web app |

What has to be closed (the webhook, the stored files and their administration) and the headers are another button, only by hand: `deploy.md`, section 4.

It does **not** check stored files, e-mails, WhatsApp, the backup (which has its own warning, see `backup.md`), or whether the site is slow. The API itself warns `ALERT_EMAIL` about the disk, the stopped queue of events, a routine that stopped and the files that were not erased (`gateways.md`), but only while it is running.

## Limits

- **It is not immediate.** GitHub may start a run late, or skip it, when it is busy. Expect 5 to 30 minutes, sometimes more. It is no promise of availability.
- **It repeats:** while the site is down, one e-mail for each run.
- **A deploy may send an e-mail:** the three tries take about 2 minutes, and a deploy that finds a table busy may take the site out for some 3 (`next-deploy.md`). A restore, with the site closed on purpose, sends one for each run. If the next run is green, there is nothing to do.
- **It may stop by itself.** GitHub turns off the schedule of a public repository after 60 days without activity. Look at the last run in the Monday check, together with the one of the backup. Whoever turns it on again receives the e-mails from then on.
- **It is public:** anyone can see in the Actions tab when the site was down, but not its address.
- **The address is not a real secret:** certificates are in public records. No protection of the site may depend on it.
- When GitHub itself is down, nobody is told.

## When the e-mail comes

1. Open the site on the phone, outside the office network. If it opens, run the workflow again.
2. The last line of the log says what failed: `api` is the API or the database, `web` is the web app. `000` in both addresses is the server, the proxy, DNS or the certificate. `200` on what failed means that another page answered in its place.
3. EasyPanel: look at which service is stopped and at its logs, before restarting anything.
