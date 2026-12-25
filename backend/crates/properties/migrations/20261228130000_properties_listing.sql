SET LOCAL lock_timeout = '3s';

-- Only in an agency: whose the property is and who looks after it. An individual account has neither.
ALTER TABLE properties.properties
    ADD COLUMN belongs_to TEXT CHECK (belongs_to IN ('agency', 'captor')),
    ADD COLUMN captor_member_id UUID,
    ADD CONSTRAINT properties_captor_check CHECK (
        CASE belongs_to WHEN 'agency' THEN true WHEN 'captor' THEN captor_member_id IS NOT NULL
        ELSE captor_member_id IS NULL END);
