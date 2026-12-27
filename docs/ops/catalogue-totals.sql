-- Used only by catalogue-totals.md. Checked by backend/app/src/tests/catalogue_operation.rs.
-- It changes nothing. The day and the 30 days are the ones that the API counts (criterion 31 of docs/product/catalogue.md).
BEGIN READ ONLY;
WITH today AS (SELECT (now() AT TIME ZONE 'America/Sao_Paulo')::date AS day),
     shown AS (SELECT workspace_id, count(DISTINCT offer_id) AS total FROM catalogue.showings, today
                WHERE shown_on > day - 30 GROUP BY workspace_id),
     opened AS (SELECT workspace_id, count(DISTINCT offer_id) AS total FROM catalogue.readings, today
                 WHERE read_on > day - 30 GROUP BY workspace_id)
SELECT workspace_id AS account, coalesce(shown.total, 0) AS shown_30_days, coalesce(opened.total, 0) AS opened_30_days,
       coalesce(t.pages, 0) AS pages_today, coalesce(t.shown, 0) AS shown_today, coalesce(t.opened, 0) AS opened_today,
       b.blocked_at IS NOT NULL AS is_blocked
  FROM shown FULL JOIN opened USING (workspace_id) CROSS JOIN today
  LEFT JOIN catalogue.daily_totals t USING (workspace_id, day)
  LEFT JOIN catalogue.blocks b USING (workspace_id)
 ORDER BY shown_30_days DESC, opened_30_days DESC, account LIMIT 100;
COMMIT;
