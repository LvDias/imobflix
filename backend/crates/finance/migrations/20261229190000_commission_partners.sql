SET LOCAL lock_timeout = '3s';

ALTER TABLE finance.commissions
    ADD COLUMN partner_name TEXT,
    ADD COLUMN partner_creci TEXT,
    ADD COLUMN partner_creci_state TEXT,
    ADD COLUMN partner_percentage NUMERIC(7, 4)
        CHECK (partner_percentage > 0 AND partner_percentage <= 100),
    ADD COLUMN partner_share_cents BIGINT,
    ADD COLUMN partner_planned_on DATE,
    ADD CONSTRAINT commissions_partner_rule CHECK (
        CASE num_nonnulls(partner_name, partner_creci, partner_creci_state, partner_share_cents)
            WHEN 4 THEN amount_cents IS NOT NULL
                AND partner_share_cents BETWEEN 1 AND amount_cents
            WHEN 0 THEN partner_percentage IS NULL AND partner_planned_on IS NULL
            ELSE FALSE
        END),
    DROP CONSTRAINT commissions_issue_reason_check,
    ADD CONSTRAINT commissions_issue_reason_check
        CHECK (issue_reason IN ('received', 'transfer', 'passed_on'));

ALTER TABLE finance.entries
    DROP CONSTRAINT entries_origin_check,
    ADD CONSTRAINT entries_origin_check CHECK (origin IN
        ('manual', 'statement', 'transfer', 'charge', 'loan', 'commission', 'commission_share')),
    DROP CONSTRAINT entries_origin_rule,
    ADD CONSTRAINT entries_origin_rule CHECK (
        (origin_id IS NOT NULL) = (origin IN ('charge', 'loan', 'commission', 'commission_share')));

DROP INDEX finance.entries_commission_idx;
CREATE INDEX entries_commission_idx ON finance.entries (origin_id)
    WHERE origin IN ('commission', 'commission_share');

CREATE UNIQUE INDEX entries_commission_share_key ON finance.entries (workspace_id, origin_id)
    WHERE origin = 'commission_share' AND deleted_at IS NULL;
