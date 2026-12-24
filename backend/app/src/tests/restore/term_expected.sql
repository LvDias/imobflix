-- One line for each customer who left: what waits for the broker, and what the agency has.
SELECT concat_ws(' ', n,
       CASE WHEN p.id IS NULL THEN 'to copy' WHEN p.content IS NOT NULL THEN 'waits' ELSE 'empty' END,
       (SELECT count(*) FROM customers.departure_package_files f WHERE f.package_id = p.id) || '/'
           || (SELECT count(*) FROM customers.departure_package_fields f WHERE f.package_id = p.id) || '/'
           || (SELECT count(*) FROM customers.departure_package_deals k WHERE k.deal_id = id('d', n) AND k.content IS NOT NULL AND k.arrived_as IS NULL),
       CASE WHEN l.original_erased_at IS NULL THEN 'original' ELSE 'erased' END,
       num_nonnulls(c.rg, d.description, v.body, nullif(b.file_name, '')) || '/'
           || (SELECT count(*) FROM customers.departure_fields f WHERE f.contact_id = c.id) || '/'
           || (SELECT count(*) FROM customers.departure_files f WHERE f.contact_id = c.id),
       CASE WHEN num_nonnulls(c.anonymized_at, c.deleted_at, b.deleted_at) = 0 THEN 'here' ELSE 'gone' END,
       CASE WHEN c.transferred_at IS NOT NULL THEN 'left' END,
       CASE WHEN l.document_hash IS NOT NULL THEN 'hash' END) AS state
  FROM generate_series(31, 42) n
  JOIN customers.contacts c ON c.id = id('c', n)
  JOIN customers.deals d ON d.id = id('d', n)
  JOIN customers.activities v ON v.id = id('v', n)
  JOIN customers.contact_documents b ON b.id = id('b', n)
  JOIN customers.departure_contacts l ON l.contact_id = c.id
  LEFT JOIN customers.departure_packages p ON p.contact_id = c.id
 ORDER BY n
