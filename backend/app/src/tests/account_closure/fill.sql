-- One row of an account and of one of its people in every table, linked as the foreign keys say. All of it is of 2001,
-- so that nothing holds the erasure. Runs on a database without the checks of the columns. Reads the table "filling".
DO $$ DECLARE
    account uuid;
    person uuid;
    member uuid;
    tables text[];
    target text;
    link record;
    field record;
    content jsonb;
    kept jsonb;
    filled jsonb;
    names text;
    advanced boolean;
BEGIN
    -- ON CONFLICT refuses a table whose unique key waits for the commit, as the position of a photo.
    SET CONSTRAINTS ALL IMMEDIATE;
    SELECT f.account, f.person INTO STRICT account, person FROM filling f;
    SELECT id INTO STRICT member FROM auth.members WHERE workspace_id = account AND user_id = person;
    SELECT jsonb_build_object(
        'auth.users', (SELECT to_jsonb(t) FROM auth.users t WHERE id = person),
        'auth.workspaces', (SELECT to_jsonb(t) FROM auth.workspaces t WHERE id = account),
        'auth.members', (SELECT to_jsonb(t) FROM auth.members t WHERE id = member),
        'billing.plans', (SELECT to_jsonb(t) FROM billing.plans t LIMIT 1),
        'auth.account_closures', '{}'::jsonb, 'customers.erased_accounts', '{}'::jsonb,
        'auth.rate_limits', '{}'::jsonb, 'assistant.spend_warnings', '{}'::jsonb,
        'sites.retired_addresses', '{}'::jsonb) INTO filled;
    SELECT array_agg(oid::regclass::text) INTO tables FROM pg_class
     WHERE relkind = 'r' AND relname <> '_sqlx_migrations' AND NOT filled ? oid::regclass::text
       AND relnamespace::regnamespace::text NOT IN ('pg_catalog', 'information_schema', 'public')
       AND relnamespace::regnamespace::text NOT LIKE 'pg\_%';

    WHILE cardinality(tables) > 0 LOOP
        advanced := false;
        FOREACH target IN ARRAY tables LOOP
            CONTINUE WHEN EXISTS (
                SELECT 1 FROM pg_constraint WHERE contype = 'f' AND conrelid = target::regclass
                   AND confrelid <> conrelid AND NOT filled ? confrelid::regclass::text);
            content := '{}';
            FOR field IN
                SELECT attname::text AS name, format_type(atttypid, NULL) AS kind FROM pg_attribute
                 WHERE attrelid = target::regclass AND attnum > 0 AND NOT attisdropped AND attgenerated = ''
            LOOP
                content := content || jsonb_build_object(field.name, CASE
                    WHEN field.name ~ 'workspace_id$' THEN to_jsonb(account)
                    WHEN field.kind = 'uuid[]' AND field.name ~ 'user_ids$' THEN jsonb_build_array(person)
                    WHEN field.kind = 'uuid[]' AND field.name ~ 'member_ids$' THEN jsonb_build_array(member)
                    WHEN field.kind LIKE '%[]' THEN '[]'
                    WHEN field.name ~ 'user_id$|^(invited_by|actor_id|responsible_id|assignee_id|author_id)$' THEN to_jsonb(person)
                    WHEN field.name ~ 'member_id$' THEN to_jsonb(member)
                    WHEN field.kind = 'uuid' THEN to_jsonb(gen_random_uuid())
                    WHEN field.kind = 'date' THEN '"2001-01-01"'
                    WHEN field.kind = 'timestamp with time zone' THEN '"2001-01-01T12:00:00Z"'
                    WHEN field.kind = 'time without time zone' THEN '"12:00"'
                    WHEN field.kind = 'boolean' THEN 'false'
                    WHEN field.kind IN ('smallint', 'integer', 'bigint', 'numeric') THEN '1'
                    WHEN field.kind = 'jsonb' THEN '{}'
                    WHEN field.kind = 'bytea' THEN '"\\x01"'
                    WHEN field.kind IN ('text', 'character varying', 'character') THEN to_jsonb(gen_random_uuid()::text)
                END);
                IF content -> field.name IS NULL OR content -> field.name = 'null' THEN
                    RAISE EXCEPTION 'nobody said how to fill %.% (%)', target, field.name, field.kind;
                END IF;
            END LOOP;
            FOR link IN
                SELECT confrelid::regclass::text AS parent, confrelid = conrelid AS is_own, own.attname::text AS name, there.attname::text AS parent_name
                  FROM pg_constraint, unnest(conkey, confkey) AS pair (mine, theirs),
                       LATERAL (SELECT attname FROM pg_attribute WHERE attrelid = conrelid AND attnum = pair.mine) own,
                       LATERAL (SELECT attname FROM pg_attribute WHERE attrelid = confrelid AND attnum = pair.theirs) there
                 WHERE contype = 'f' AND conrelid = target::regclass
            LOOP
                IF NOT link.is_own THEN
                    content := content || jsonb_build_object(link.name, filled -> link.parent -> link.parent_name);
                ELSIF link.name <> 'workspace_id' THEN
                    content := content || jsonb_build_object(link.name, NULL);
                END IF;
            END LOOP;
            SELECT string_agg(quote_ident(key), ', ') INTO names FROM jsonb_object_keys(content) key;
            BEGIN
                EXECUTE format('INSERT INTO %1$s AS t (%2$s) SELECT %2$s FROM jsonb_populate_record(NULL::%1$s, $1) RETURNING to_jsonb(t)', target, names)
                   INTO kept USING content;
            -- One for each account or person: the one that is already there.
            EXCEPTION WHEN unique_violation THEN
                names := CASE WHEN content ? 'workspace_id' THEN 'workspace_id' ELSE 'user_id' END;
                EXECUTE format('SELECT to_jsonb(t) FROM %s t WHERE %I = $1 LIMIT 1', target, names)
                   INTO STRICT kept USING (content ->> names)::uuid;
            END;
            filled := filled || jsonb_build_object(target, kept);
            tables := array_remove(tables, target);
            advanced := true;
        END LOOP;
        IF NOT advanced THEN
            RAISE EXCEPTION 'these tables refer to each other: %', tables;
        END IF;
    END LOOP;
END $$;
