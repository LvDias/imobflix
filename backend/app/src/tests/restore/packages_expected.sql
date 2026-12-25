-- One line for each: its package with its files and people, what the agency has, and whether it is in the individual account.
SELECT concat_ws(' ', n,
       CASE WHEN k.id IS NULL THEN 'to copy' WHEN k.content IS NOT NULL THEN 'waits' WHEN k.erased_at IS NOT NULL THEN 'erased' ELSE 'arrived' END,
       (SELECT count(*) FROM properties.departure_package_files f WHERE f.package_id = k.id) || '/'
           || (SELECT count(*) FROM properties.departure_package_people q WHERE q.package_id = k.id),
       coalesce(p.street, CASE WHEN p.id IS NULL THEN 'lost' ELSE 'emptied' END),
       (SELECT count(*) FROM properties.documents d WHERE d.property_id = p.id) || '/'
           || (SELECT count(*) FROM properties.owners o WHERE o.property_id = p.id),
       CASE WHEN d.original_erased_at IS NOT NULL THEN 'erased' END,
       CASE WHEN EXISTS (SELECT 1 FROM properties.arrivals a JOIN properties.properties t ON t.id = a.property_id WHERE a.package_id = k.id) THEN 'there' END) AS state
  FROM generate_series(50, 61) n
  LEFT JOIN properties.departure_packages k ON k.property_id = id('i', n)
  LEFT JOIN properties.properties p ON p.id = id('i', n)
  LEFT JOIN properties.departure_properties d ON d.property_id = id('i', n)
 ORDER BY n
