-- Used only by platform-team.md, as the owner of the tables. Checked by backend/app/src/tests/platform_team_script.rs.
-- One transaction: if anything fails, nothing is applied. The preview has ROLLBACK in the last line.
-- The API may only read this table: nobody enters the team by a flaw in it.
BEGIN;
SET LOCAL lock_timeout = '10s';
CREATE TEMP TABLE asked ON COMMIT DROP AS SELECT :'step'::text AS step, :'person'::uuid AS person, nullif(:'two_steps', '')::uuid AS two_steps;
CREATE TEMP TABLE done (result text) ON COMMIT DROP;

DO $$ DECLARE
    request asked%ROWTYPE;
    login auth.users%ROWTYPE;
    enrolment uuid;
    written uuid;
    missing text[] := '{}';
BEGIN
    SELECT * INTO STRICT request FROM asked;
    IF request.step NOT IN ('add', 'remove') THEN
        RAISE EXCEPTION 'nothing changed: the step is add or remove';
    END IF;
    -- erase-account.sql takes the same row first: nobody enters the team while their login is being closed.
    SELECT * INTO login FROM auth.users WHERE id = request.person FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'nothing changed: nobody has this id';
    END IF;
    SELECT two_factor_id INTO written FROM auth.platform_members WHERE user_id = request.person AND removed_at IS NULL;

    IF request.step = 'remove' THEN
        UPDATE auth.platform_members SET removed_at = now() WHERE user_id = request.person AND removed_at IS NULL;
        INSERT INTO done VALUES (CASE WHEN written IS NULL THEN 'was not in the team, nothing to do' ELSE 'removed' END);
        RETURN;
    END IF;

    IF login.deleted_at IS NOT NULL THEN
        RAISE EXCEPTION 'nothing changed: the login is closed';
    END IF;
    SELECT id INTO enrolment FROM auth.two_factors WHERE user_id = request.person AND enabled_at IS NOT NULL FOR SHARE;
    IF login.email_verified_at IS NULL THEN
        missing := missing || 'the e-mail is not confirmed'::text;
    END IF;
    IF login.phone_verified_at IS NULL THEN
        missing := missing || 'the phone is not confirmed'::text;
    END IF;
    IF enrolment IS NULL THEN
        missing := missing || 'the two steps are off'::text;
    END IF;
    IF cardinality(missing) > 0 THEN
        RAISE EXCEPTION 'nothing changed: %', array_to_string(missing, '; ');
    END IF;
    -- The person said when they turned these on, in the call: who was called is who is added.
    IF request.two_steps IS DISTINCT FROM enrolment THEN
        RAISE EXCEPTION 'nothing changed: the two steps are not the ones of step 3';
    END IF;
    -- Never taken in silence: it may be of somebody who has the mailbox and the password.
    IF written <> enrolment THEN
        RAISE EXCEPTION 'nothing changed: the two steps were set up again since this person was added';
    END IF;
    IF written = enrolment THEN
        INSERT INTO done VALUES ('was already in the team, nothing to do');
        RETURN;
    END IF;
    INSERT INTO auth.platform_members (id, user_id, two_factor_id, added_at)
    VALUES (uuidv7(), request.person, enrolment, now());
    INSERT INTO done VALUES ('added');
END $$;

SELECT done.result, asked.person,
       (SELECT count(*) FROM auth.platform_members WHERE removed_at IS NULL) AS people_in_the_team
  FROM done CROSS JOIN asked;
COMMIT;
