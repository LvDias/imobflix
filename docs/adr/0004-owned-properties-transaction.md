# ADR 0004: One transaction for a customer and the properties they own

- **Status:** Accepted by the Maestro and security-qa
- **Date:** 2026-12-24
- **Phase:** Properties, P1b
- **Spec:** `docs/product/properties.md`, criteria 15 and 19 to 21

## Context

A module never depends on another, and a write that crosses modules goes through an event (`docs/conventions/backend-architecture.md`). ADR 0003 is not a precedent. The owner of a property is a customer, so four writes cross `customers` and `properties`:

- anonymizing a customer takes them out of their properties, and empties the ones that nobody else owns;
- merging two customers moves the properties;
- removing a customer who owns a property is refused;
- a new owner must still be a customer.

Criteria 20 and 21 ask for the same transaction.

## Decision

These writes, and the two of a deal below, use both schemas in one Postgres transaction.

- **Since P1c, a deal too:** linking a deal to a property holds it (`FOR SHARE`) at the version that was copied, and closing a deal holds its property and records the owners. `customers::PropertyLock` (`app/src/deal_properties.rs`) reads and locks in `properties`, and writes nothing there.
- **Reopening a deal in an agency** locks the owners that its closing recorded together with the other customers, in the same statement, before the deal, because it ends the hold on their requests to be erased. It reads the list again after the lock and gives 409 when a merge or an erasure changed it.
- **Since P7a, a deal and a development too:** linking a deal to a development holds it (`FOR SHARE`) at the version and the catalog version that were copied, and then reads the version of the floor plan. Every write of a development, a floor plan or a price list locks the development, so none of them changes until the deal is stored. Closing a deal neither reads nor locks the development.
- Neither module knows the other. Each declares a port that receives the open connection, and `app` connects them. Each module still writes only in its own schema.
- **`customers::OwnedProperties`** (`app/src/owned_properties.rs`): `owns_any`, `list`, `export`, `developer_names`, `move_owner`, `erase_owner`, `captors`. The transaction of `customers` calls it. It is always connected, also with `PROPERTIES_ENABLED` off, because what was stored before is still erased.
- **`properties::OwnerLock`** (`app/src/property_owners.rs`): the transaction of `properties` calls it before adding an owner. It holds the customers (`FOR SHARE`, all in one statement by id) and answers which ones it held and who brought each: one who was removed, merged or anonymized is left out, and the write is refused. In an agency they come in two groups, the ones that the person sees and the ones of the property sent by a reference, because who captures it may not see their records.
- **Order of the locks, for every write (it completes ADR 0003):** memberships, customers by id, stages, deals by id, properties by id and, last, the rows of `auth.members`. A write takes only the ones it needs, never one that comes before another it already holds. The departure of a broker skips the stages, and ADR 0003 says why it may.
- **Since P4a, a rental too:** its landlords, tenants and guarantors are customers. A write of a rental holds the customers it adds, then its property and then the rental, always before `auth.members`. Anonymizing and merging take the customer, the deals and, in **one** statement by id, every property that the person owns, authorized, is in a rental of or received a transfer of a rent of; only then they read whether a rental is in force and the 5 years, because both can change until then. So do the request to erase, its routine and the term of the copy of who left. Removing a customer only reads, with the customer held: nobody enters a rental meanwhile. Merging and anonymizing move the version of the rental and of its property. **The months of a rental** hold only the property: everything that changes the contract or its people already waits for it, so the rental and its months need no lock of their own.
- **Since P3, the departure of a broker too:** `customers::hold_for_departure` ends with `OwnedProperties::lock_for_departure`, one statement by id, which also takes the ones that the broker asked to change side and somebody else captures. Two statements could take the properties of the broker, then wait for one of a customer whose holder waits for the first ones. It locks no rental and no space of photos: every write of a rental or of a file of a property takes the property first, so the row of the property protects them.
- **And the end of a hold:** `OwnedProperties::lock_waiting` takes, in one statement by id and after the deal, every property that waits in the departures that hold it, with the one the deal sells. In two, two closings could each hold what the other sells. Only then does it read who is still held, and the properties leave. A deal nobody holds takes no lock here.
- **And the copy of a property that left** (`PostgresPropertyCopyRepository::store`): everybody that the property names, in one statement by id, and then the property. It reads again who the property names, and writes nothing when that changed: nobody is locked after the property. An erasure holds the same customer first, so it finds the package written, or the copy finds the person erased.
- **And the term of its original** (`PostgresOriginalTermRepository::erase_property`): everybody that the property names, in one statement by id, the property and then its package, the order of the copy. It reads again who the property names and what is outside, and erases nothing when any of it changed. A request to erase holds its customer first, so the two wait for each other. It does not keep the property: written before the term, its routine erases the customer afterwards; written after it, it finds the property empty. No deal is locked: the row of the property stays, and the deals point to it.
- **A property that waits to leave with its broker (`leaving_since`) is only read.** `write_door::lock_property` asks it of the locked row: who manages is told why (409 `refused`), and for everybody else it does not exist. Once it left (`transferred_at`) it exists for nobody. Only the routine that finishes photos goes on.
- **The order in `properties`, since P7a:** properties, rentals, the lock of the developers of the account (`pg_advisory_xact_lock`), the development and then the space of the photos, always after customers, stages and deals and before `auth.members`. A write that chooses or renames a developer takes that lock before the development. **Linking a deal never asks for it,** and no write of a development touches a deal or a customer.
- **The listing of the site** is taken after its property and after the lock of the listings of the account, and **its offer in the catalogue** after it. Nothing is locked after the offer.
- **Since P3, one door for the writes of a property in an agency** (`WriteDoor`, in `properties`), in this order and with `lock_timeout` of 5 seconds: the membership of who writes, shared (`properties::MemberLock`, connected in `app`), always before any customer; their permissions read again, and 409 when one that the request had was lost; the customers; and the property, whose side and captor are asked again on the locked row. Who no longer sees it gets the answer of one that does not exist, who sees only the overview gets 403, and a captor or side that changed gives 409. Nothing is recorded, and a file already sent leaves the storage. A registration enters by it without a property to lock. A new captor has the membership shared beside the one of who writes, by id, and is asked what they may do after that. The owners, the authorizations and the rentals enter by it too, since they name customers. **A broker's own property only names customers that the broker brought:** who enters is checked with the customer held and the property locked, and a change of origin or a merge holds the customer and then asks `OwnedProperties::captors`, so one of the two always sees the other. An individual account passes by none of these steps. The routine that prepares the photos writes for nobody and stays outside.
- **A request to change the side of a property** is read and written only with its property locked, after the rental, so it needs no lock of its own. Accepting one takes, in this order: the memberships of who accepts and of the captor, together by id; **everybody that the property names,** in one statement by id; the property; and the request. Then it reads again who the property names, and gives 409 when that changed meanwhile: nobody is locked after the property. Whoever changes the origin of a customer, merges them or opens a request to erase them waits for the same customers. Asking only reads the customers, because who accepts asks everything again. The change of captor, the removal, the erasure of the owner and the departure of the captor or of who asked cancel the open request in their own transaction.
- **Every one of these writes moves the version of the property,** so a form opened before cannot write the address back.
- An anonymized property has `anonymized_at` and takes no change but the removal (409).

## Why an event does not serve

Between the commit and the event, the address and the registry number of a person already anonymized would still be shown and could be edited, and a property could receive an owner who no longer exists. If the event failed for good, nobody would know that the person was not erased.

## Consequences

- Both schemas must stay in the same database while this holds.
- **A new column or table of `properties` has to be decided:** `every_column_was_looked_at_by_the_erasure_of_an_owner` and `every_other_table_was_looked_at_by_the_erasure_of_an_owner` fail until it is. A new field of `PropertyData` is erased unless `Property::anonymized` keeps it.
- Photos and files (P2) are in the bucket: their keys go back to `customers` with the ones of the customer's files, and are deleted after the commit.
- Another write that crosses modules still goes through an event, or needs its own ADR.
- Properties are closed to agencies. Before they open, the departure of a broker has to decide what happens to a property whose owner leaves with them, and to the link.
