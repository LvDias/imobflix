SET LOCAL lock_timeout = '3s';

-- The e-mails of the day somebody leaves an agency. Only ids: the names are read when it is sent.
ALTER TABLE auth.notices
    ADD COLUMN departure_id UUID,
    ADD COLUMN left_member_id UUID,
    ADD COLUMN ended_by_member_id UUID,
    DROP CONSTRAINT notices_kind_check,
    ADD CONSTRAINT notices_kind_check CHECK (kind IN (
        'password_changed', 'email_changed', 'phone_changed',
        'two_factor_enabled', 'two_factor_disabled', 'second_step_blocked',
        'data_downloaded', 'left_agency', 'removed_from_agency', 'member_left'
    )),
    ADD CONSTRAINT notices_departure_check CHECK (
        num_nonnulls(departure_id, left_member_id, ended_by_member_id) =
        CASE WHEN kind IN ('left_agency', 'removed_from_agency', 'member_left') THEN 3 ELSE 0 END
    );
