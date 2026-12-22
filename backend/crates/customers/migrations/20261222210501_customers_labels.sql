ALTER TABLE customers.deal_checklist_items
    ADD COLUMN version BIGINT NOT NULL DEFAULT 1 CHECK (version > 0);
