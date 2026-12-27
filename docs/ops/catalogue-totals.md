# See who looks at the most in the catalogue

For when somebody complains that their properties are being copied, or when the log has `an account is near a number of the catalogue`. It changes nothing, and shows no name and nothing of what was looked for: only the id of each account and its numbers. The captor is not told who looked (criterion 32 of `docs/product/catalogue.md`).

Copy `docs/ops/catalogue-totals.sql` to an empty folder on the server and work from it. Change only `<postgres>`:

```
docker exec -i <postgres> psql -q -v ON_ERROR_STOP=1 -U imobflix -d imobflix < catalogue-totals.sql
```

It worked if it shows a table with these columns, one line for each account, the ones that saw the most first, 100 at most. `(0 rows)` means that nobody looked at anything in the last 30 days.

| Column | What it is | The account stops at |
|---|---|---|
| `account` | the id of the account | |
| `shown_30_days` | different properties in its lists, in 30 days | 3,000 |
| `opened_30_days` | different properties it opened, in 30 days | 400 |
| `pages_today` | pages of the list, today | 40 |
| `shown_today` | different properties in its lists, today | 300 |
| `opened_today` | different properties it opened, today | 60 |
| `is_blocked` | `t`: blocked in the catalogue | |

The numbers of the last column are the ones to begin with. If EasyPanel has another in `CATALOGUE_…_PER_…`, that one counts.

**A high number proves nothing.** Who works much in a large city also has it. What calls for a question is every day near the number, or almost nothing opened with thousands shown. Write to the person first. Only then, if it is copying, follow `catalogue-block.md`.

- `ERROR` with `relation "catalogue.showings" does not exist`: the version on the air has no catalogue. There is nothing to see.
- After a restore, what was seen after the backup may be lost, so the numbers start lower.
