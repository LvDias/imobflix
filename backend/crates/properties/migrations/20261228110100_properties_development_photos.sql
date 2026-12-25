SET LOCAL lock_timeout = '3s';

ALTER TABLE properties.floor_plans ADD CONSTRAINT floor_plans_workspace_id_unique UNIQUE (workspace_id, id);

-- A photo is of one property, of one development or of one floor plan.
ALTER TABLE properties.photos
    ALTER COLUMN property_id DROP NOT NULL,
    ADD COLUMN development_id UUID,
    ADD COLUMN floor_plan_id UUID,
    ADD FOREIGN KEY (workspace_id, development_id) REFERENCES properties.developments (workspace_id, id),
    ADD FOREIGN KEY (workspace_id, floor_plan_id) REFERENCES properties.floor_plans (workspace_id, id),
    ADD CONSTRAINT photos_one_owner CHECK (num_nonnulls(property_id, development_id, floor_plan_id) = 1),
    ADD CONSTRAINT photos_development_position_unique UNIQUE (workspace_id, development_id, position) DEFERRABLE INITIALLY DEFERRED,
    ADD CONSTRAINT photos_development_action_unique UNIQUE (workspace_id, development_id, sent_by_member_id, action_id),
    ADD CONSTRAINT photos_development_content_unique UNIQUE (workspace_id, development_id, sha256),
    ADD CONSTRAINT photos_floor_plan_position_unique UNIQUE (workspace_id, floor_plan_id, position) DEFERRABLE INITIALLY DEFERRED,
    ADD CONSTRAINT photos_floor_plan_action_unique UNIQUE (workspace_id, floor_plan_id, sent_by_member_id, action_id),
    ADD CONSTRAINT photos_floor_plan_content_unique UNIQUE (workspace_id, floor_plan_id, sha256);
