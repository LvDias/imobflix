-- The list only grows: every value it had stays accepted.
SET LOCAL lock_timeout = '3s';
ALTER TABLE customers.contact_data_facts DROP CONSTRAINT contact_data_facts_block_check;
ALTER TABLE customers.contact_data_facts ADD CONSTRAINT contact_data_facts_block_check CHECK (block IN
    ('name', 'whatsapp', 'email', 'document', 'rg', 'address', 'birth_date', 'marital_status', 'profession'));
