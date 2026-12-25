SET LOCAL lock_timeout = '3s';

-- What the captor of a property reads of a deal, instead of the name that the agency gives to its stage.
ALTER TABLE customers.stages ADD COLUMN simple_stage TEXT;

-- By its name, or by the stage before it in the board.
WITH known AS NOT MATERIALIZED (
    SELECT id, workspace_id, position, deleted_at,
           CASE WHEN name_key = 'em contato' THEN 'in_contact'
                WHEN name_key = 'visita' THEN 'visit'
                WHEN name_key = 'proposta' THEN 'proposal'
                WHEN name_key = 'documentacao' OR kind = 'documentation' THEN 'documentation' END AS simple
      FROM customers.stages WHERE kind IN ('open', 'documentation')
)
UPDATE customers.stages s SET simple_stage = CASE s.kind
    WHEN 'new' THEN 'received'
    WHEN 'closed' THEN 'closed'
    WHEN 'lost' THEN 'not_advanced'
    ELSE coalesce(
        (SELECT k.simple FROM known k WHERE k.id = s.id),
        (SELECT k.simple FROM known k WHERE k.workspace_id = s.workspace_id AND k.deleted_at IS NULL
            AND k.simple IS NOT NULL AND k.position < s.position ORDER BY k.position DESC LIMIT 1),
        'in_contact')
    END;

ALTER TABLE customers.stages
    ALTER COLUMN simple_stage SET NOT NULL,
    ADD CONSTRAINT stages_simple_of_kind CHECK (CASE kind
        WHEN 'new' THEN simple_stage = 'received'
        WHEN 'closed' THEN simple_stage = 'closed'
        WHEN 'lost' THEN simple_stage = 'not_advanced'
        ELSE simple_stage IN ('in_contact', 'visit', 'proposal', 'documentation') END);

-- Empty in the deals of before: the page shows no date.
ALTER TABLE customers.deals ADD COLUMN simple_stage_since TIMESTAMPTZ;
