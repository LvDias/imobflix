# Properties frontend

`frontend/features/properties`, over the crate `properties`. Behavior: `product/screens/properties.md`. The menu item and every address under `/imoveis` need `properties_enabled` of `/api/me` and `property:read`: turned off, the page does not exist (`flag` in `components/shared/nav-items.ts`, `PagePermission`).

| Path | What |
|---|---|
| `shared/api/use-properties.ts` | calls and types. Every key starts with `propertiesKey`; a write puts the answer in `propertyKey(id)` and refreshes the rest |
| `shared/fields.ts`, `shared/details.ts` | which fields a category and a purpose have, and the form values of the features. The same table is in the crate (`value_objects/field.rs`): change both |
| `shared/format.ts` | areas, main features and the automatic title, with the rule of the crate |
| `list/` | `/imoveis`: list, filters in the address, registration |
| `record/` | `/imoveis/{id}` |
| `search/` | what the deal gets from `app/`: `PropertySearch` and `LinkedProperty` |
| `removed/` | `/imoveis/removidos` |
| `developments/` | `/imoveis/empreendimentos`, only with `developments_enabled` (`DevelopmentsOnly`). Its keys start with `developmentsKey`, under `propertiesKey`. It uses the filters of `list/`, `RecordForm` and `LongTextForm` of `record/`, and `RemovedPage` |

## Sections of the record

One component per section, in `record/components`. `property-page.tsx` lists them in order, with their ids and titles.

- **Editing:** `EditableSection` with a form over `PropertyForm`. Each form sends only its own fields and the version read when its sheet opened. `isReady` stops the save to ask something first, `isHandled` takes a refusal that the form shows itself, and `field` is where the focus starts when the person came from "Falta preencher".
- **A section of another feature** never enters `features/properties`: the route in `app/(app)/imoveis/[id]/page.tsx` gives it to `PropertyPage` in `extra`:

  ```tsx
  const extra: ExtraSection[] = [
    { id: "proprietarios", title: "Proprietários", place: "side", permission: "customer:read", Content: OwnersSection },
    { id: "matricula", title: "Matrícula", place: { after: "location" }, permission: "customer:document", Content: RegistryNumberSection },
  ];
  ```

  `Content` is a client component. It gets `{ id, title, property, onMissing }`, where `property` is `components["schemas"]["PropertyDto"]`, and draws its own `RecordSection` with that `id`, which "Ir para" uses. With a section in `place: "side"` the page gets its second column from `lg` on. Without `permission` of the reader the section is neither drawn nor listed.

  With `missing: { label, before }` it also has an item in "Falta preencher", which the API does not know: the section calls `onMissing(id, solve)` while something is missing, where `solve` leads to it, and `onMissing(id, null)` when it is not. It says nothing while it loads or after a failure.
- **"Trocar captador"** needs the members, which are of customers: `app/` gives `Captor` (`CaptorSlot`, in `record/components/listing-section.tsx`), drawn under "Captação".
- **The deals** belong to customers too. `app/` gives `deals` (`DealSlots`, in `record/components/deal-slots.ts`): the button "Criar negócio" and how many deals are open and closed, for the alert, "Mudar situação" and the question of the removal. The page of a development gets `DevelopmentDealSlots` (`developments/components/deal-slots.ts`): its section "Negócios" and the "Criar negócio" of each floor plan. Its "Arquivos" comes the same way, in `files` (`DevelopmentFiles`, in `features/customers/properties/components/development-files.tsx`), because the list and the sending of files are of customers. The other way, the page of a deal gets `DealUnit` (`developments/components/deal-unit.tsx`) as the `Unit` of `DevelopmentSlots`: customers give it the deal and save the choice, and everything about the unit and its reservation stays here, only with `development_units_enabled`. `search/components/search-box.tsx` is the search of both, one kind of record each time.
- **"Enviar no WhatsApp"** needs the profile, another feature: `app/` has the button of the property (`send-property.tsx`) and gives `send` (`SendSlots`, in `developments/components/floor-plans-section.tsx`) to the page of a development, with the button of each floor plan and the notices above them. Both sign with `useSignature` (`features/profile/components/use-signature.tsx`), the only place that says when a CRECI goes in a text. What a customer may read is in the `text-to-send.ts` of each one.
- **The texts and the photos of what is published** ("Conferir textos e fotos") are of `components/shared/listing-copy`, used by `features/my-site` and by `features/catalogue/offer`. `CopyFields` has the fields; `OfferForm` has the steps of the catalogue. It draws "Como os outros vão ver" with the component that the route gives in `Preview`, which is the body of the page of the catalogue: a feature does not import another.
- **The keys of the catalogue between brokers are all in `lib/catalogue-keys.ts`,** with what each change makes old (`rereadRequests`, `changedByOffer`). No change reads the list "Encontrar" again: each of its pages counts in the limit of the day. `CatalogueWatch` is in the layout of the app, and not in the pages of the catalogue, for the same reason.
- **A section of properties itself** (photos, for example) enters `sections` and `main` in `property-page.tsx`.
- **The photos of a property, of a development and of a floor plan** are the same pieces: `record/api/photo-album.ts` says the route, the limit and the words of each one.
- **The addresses of the photos** are signed and change in every answer. `use-photos.ts` keeps the ones on the screen for 8 minutes, so that the browser does not download the same picture again, and asks again when the oldest one gets there. They go in a plain `img`: `next/image` would keep a copy after the photo is removed. Accepted limit: the signed route sets no `Cache-Control`, so the browser may keep the picture on disk after the person signs out.
- **What changed the property outside a section** (owners, photos) invalidates `["properties", "record", id]`: the record, "Falta preencher" and the history come again.

## A property whose owner was anonymized

With `anonymized_at` the page shows a notice and only what is in `staysErased` (`property-page.tsx`), without editing and without any `extra`, but the ones with `staysErased: true` ("Negócios"). A new section that has to stay enters that list. The API writes the change of its status without an author.

## Rules

- The address is never in a URL, a tab title, a notice nor the history: the history says "Localização alterada" and nothing else.
- The pages left behind stay in the document, hidden, with the same ids: to find a title or a section by the document use `shownTitle` and `shownElement` (`components/shared/shown-element.ts`).
- `staysOutOfAddress` decides what the search may put in the address, as in customers. With `useSearchesOwners` nothing typed goes there: it may be the name of an owner, and `useProperties` sends it in the body of `POST /properties/searches`, whose answer is not kept in memory after the page is left.
