SET LOCAL lock_timeout = '3s';

ALTER TABLE customers.contacts
    DROP CONSTRAINT contacts_source_check,
    ADD CONSTRAINT contacts_source_check CHECK (source IN ('organic', 'ad', 'repurchase', 'action', 'agency_list', 'capture', 'site', 'other'));

ALTER TABLE customers.leads
    DROP CONSTRAINT leads_source_check,
    ADD CONSTRAINT leads_source_check CHECK (source IN ('organic', 'ad', 'repurchase', 'action', 'agency_list', 'capture', 'site', 'other'));
