-- Every file that the database mentions: its path in the bucket, and who mentions it, only by ids.
-- A new column that holds a file goes here too: backend/app/src/tests/cited_files.rs falls until then.
-- A file of who left that the operation already declared lost is not waited for. Of a package, the account they left is not said.
SELECT photo_workspace_id || '/' || photo_key, format('foto do perfil; conta %s; pessoa %s', photo_workspace_id, user_id)
  FROM auth.broker_profiles WHERE photo_key IS NOT NULL
UNION ALL
SELECT creci_card_workspace_id || '/' || creci_card_key, format('carteira do CRECI; conta %s; pessoa %s', creci_card_workspace_id, user_id)
  FROM auth.broker_profiles WHERE creci_card_key IS NOT NULL
UNION ALL
SELECT s.workspace_id || '/site-portraits/' || s.portrait_key || '/' || (size ->> 'width') || '.webp',
       format('foto do corretor no site; conta %s; pessoa %s', s.workspace_id, s.user_id)
  FROM sites.sites s, jsonb_array_elements(s.portrait_sizes) AS size WHERE s.portrait_key IS NOT NULL
UNION ALL
SELECT d.workspace_id || '/' || d.storage_key,
       format('documento de cliente; conta %s; %s', d.workspace_id, coalesce('cliente ' || d.contact_id, 'negócio ' || d.deal_id))
  FROM customers.contact_documents d
 WHERE d.deleted_at IS NULL AND NOT EXISTS (
       SELECT FROM customers.departure_losses x WHERE x.workspace_id = d.workspace_id AND x.document_id = d.id
          AND x.reason = 'lost' AND x.ended_at IS NULL)
UNION ALL
SELECT workspace_id || '/' || attachment_key, format('comprovante de pedido de apagar; conta %s; cliente %s', workspace_id, contact_id)
  FROM customers.erasure_requests WHERE attachment_key IS NOT NULL
UNION ALL
SELECT k.departure_id || '/' || f.storage_key,
       format('documento de cliente que saiu; saída %s; cliente %s', k.departure_id, k.contact_id)
  FROM customers.departure_package_files f JOIN customers.departure_packages k ON k.id = f.package_id
 WHERE f.storage_key IS NOT NULL AND NOT EXISTS (
       SELECT FROM customers.departure_losses x WHERE x.departure_id = k.departure_id AND x.document_id = f.document_id
          AND x.reason = 'lost' AND x.ended_at IS NULL)
UNION ALL
SELECT p.workspace_id || '/property-photos/' || p.file_id || '/' || name, format('foto; conta %s; %s', p.workspace_id,
       coalesce('imóvel ' || p.property_id, 'empreendimento ' || p.development_id, 'planta ' || p.floor_plan_id))
  FROM properties.photos p,
       unnest(ARRAY['original'] || ARRAY(SELECT width || CASE WHEN p.logo_version > 0 THEN '-' || p.logo_version ELSE '' END || '.webp'
                                            FROM unnest(p.version_widths) AS width)) AS name
 WHERE NOT EXISTS (
       SELECT FROM properties.departure_losses x WHERE x.workspace_id = p.workspace_id AND x.file_id = p.id
          AND x.reason = 'lost' AND x.ended_at IS NULL)
UNION ALL
SELECT workspace_id || '/' || storage_key, format('logo das fotos; conta %s', workspace_id)
  FROM properties.photo_logos WHERE storage_key IS NOT NULL
UNION ALL
SELECT f.workspace_id || '/' || f.storage_key, format('%s; conta %s; %s', f.kind, f.workspace_id, f.owner)
  FROM (SELECT id, workspace_id, storage_key, 'documento de imóvel' AS kind, 'imóvel ' || property_id AS owner FROM properties.documents
        UNION ALL
        SELECT id, workspace_id, storage_key, 'autorização', 'imóvel ' || property_id FROM properties.authorizations
        UNION ALL
        SELECT id, workspace_id, storage_key, 'arquivo de locação', 'locação ' || rental_id FROM properties.rental_files
        UNION ALL
        SELECT id, workspace_id, storage_key, 'arquivo de empreendimento', 'empreendimento ' || development_id FROM properties.development_files) f
 WHERE f.storage_key IS NOT NULL AND NOT EXISTS (
       SELECT FROM properties.departure_losses x WHERE x.workspace_id = f.workspace_id AND x.file_id = f.id
          AND x.reason = 'lost' AND x.ended_at IS NULL)
UNION ALL
SELECT k.departure_id || '/' || f.storage_key,
       format('arquivo de imóvel que saiu; saída %s; imóvel %s', k.departure_id, k.property_id)
  FROM properties.departure_package_files f JOIN properties.departure_packages k ON k.id = f.package_id
 WHERE f.storage_key IS NOT NULL AND NOT EXISTS (
       SELECT FROM properties.departure_losses x WHERE x.departure_id = k.departure_id AND x.file_id = f.of_id
          AND x.reason = 'lost' AND x.ended_at IS NULL);
