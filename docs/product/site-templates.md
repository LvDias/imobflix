# Templates of the broker's site

**Approved on 2026-12-26** ("Decisions", at the end). Screens: `screens/site-templates.md`. **[confirmar]** waits for a lawyer or for the council, and † is a text that waits for review.

The public site of a broker has ready templates, and the broker can also create their own. The site of an agency comes in the next project.

## In short

- A template is an **arrangement of blocks that are ours:** which ones, in which order, how big, with which colour and pictures. It has no text, HTML, CSS, script nor address.
- The site keeps **a copy** of the arrangement it uses. So nothing done to a template changes a site on the air, unless somebody asks.
- Texts, properties, highlights, contact and address belong to the site. Changing the template touches none of them.

## Order of delivery

| | What | When |
|---|---|---|
| **M0** | Columns and table in the first migration of `sites`, empty | with the first version of the site. No route, no screen |
| **M1** | Four ready templates, chosen by thumbnail, with preview and undo | **before the first real site is turned on** |
| **M2** | "Criar modelo": create, edit, duplicate, delete | right after. It does not hold M1 nor the site |
| **M3** | Pictures sent by the broker | later, with a spec of its own |

## 1. What a template has

1. **Fixed in every template, and not in the arrangement,** so there is no way to take them off:
   - the header and the footer with name, title and CRECI, the links of the menu, the notices, "Como o Imobflix trata os dados" and the policy;
   - the form with its consent, the trap and the proof of what was read;
   - every rule of what is public: a template chooses **where** a property appears, never **which data** of it;
   - code and price of a card, "Reservado", the fonts, the sizes of the text and the light look.
2. **The opening is always first,** with name, title, CRECI, phrase and buttons. The other blocks of the home:

| Block | May leave | Options |
|---|---|---|
| Opening | no | size: large, small. Picture |
| Search | yes | |
| Highlights | yes | size: first one large, all equal, in a list. Up to 3 or up to 6 |
| About: the presentation of the profile | yes | |
| Areas: cities and neighbourhoods | yes | |
| Contact | **no**, it may change place | |

3. Each block at most once. The page Contato has only the choice of its picture, which appears from `lg`: on a phone it would push the form away. **List, property and "Sobre" are the same in every template** in this release.
4. **Pictures,** chosen, never sent, until M3: "Minha foto", "Capa do primeiro destaque", one photo of a property **that is on the site**, or none. A photo of a property comes with its title and leads to it.
5. **Colour:** one of the nine ready ones of the site. Nobody types a colour.

## 2. The ready ones

| Key | Name † | Order | Highlights |
|---|---|---|---|
| `showcase` | "Vitrine" | large opening with picture, search, highlights, areas, contact | first one large. With a picture in the page Contato. **The default** |
| `portrait` | "Apresentação" | large opening with the photo of the broker, about, highlights, areas, contact | equal, up to 3 |
| `direct` | "Busca primeiro" | small opening without a picture, search, highlights, contact | equal, up to 6 |
| `districts` | "Bairros" | small opening with the photo of the broker, areas, search, highlights, contact | in a list, up to 6 |

6. They live in the code, tested in the nine colours. They are not edited nor deleted: "Criar modelo" starts from one of them.
7. **A new version of a ready one does not change a site that uses it:** the site has its copy.

## 3. When something is missing

Decided at each reading, in the server, and the same in every template. **Never an empty frame, a sample photo nor a space kept.**

| Missing | What appears |
|---|---|
| **Opening,** "Minha foto", and there is no photo of the broker | no picture and no initials, with the text in the whole width |
| **Opening,** a photo of a property, and it left the site or was removed | the photo of the broker; without one, no picture. **Never** the cover of the first highlight |
| **Opening,** a photo of a property that the highlights already show | the one of the **opening** leaves, for the photo of the broker; without one, no picture. The property stays in the highlights |
| **Page Contato,** the picture chosen left | the cover of the first highlight; without one, the photo of the broker; without one, no picture, with the text in the whole width |
| Highlights: none chosen | the last ones published |
| "First one large" with 1 or 2 properties | 1: one large. 2: two equal |
| "First one large" and the photo of the first is narrower than 1,024 px | equal |
| No property at all | search and highlights give place to "Novos imóveis em breve." and the request for contact |
| Fewer than 4 properties | no search |
| No presentation, no areas | the block does not appear |

The choice stays kept: when the property is back after a hold, such as an authorization that ended or a text to check, the photo appears again. **After "Tirar do site" it does not:** choosing the property again gives its photos new keys, and the broker chooses the photo again in the template. Keeping the old keys would open their old public addresses again. In "Meu site" a line says what is not appearing and why.

## 4. Choosing, undoing, deleting

8. **Changing the template of the site** copies the arrangement and the colour to the site, in one transaction with its `version`. Phrase, properties, highlights, address and contact stay as they are. On the air it changes at the next request.
9. **Undo:** the arrangement and the colour of before are kept, one step. "Voltar ao anterior" exchanges the two, so undoing may also be undone.
10. **Own templates are of the account,** up to 20, with a name that is not repeated. Who has `workspace:write` creates and changes them. The name is never public.
11. **Editing a template that the site uses does not change the site.** After saving, the screen asks: "Usar no site agora?" Until then it says "Seu site usa a versão anterior deste modelo."
12. **Deleting a template that a site uses:** the site goes on **exactly as it is**, with its copy. "Meu site" says "Modelo próprio, já apagado da lista", and "Salvar como modelo" makes one from what is on the air. The deletion is for good, after a question.
13. **Duplicating** gives "{nome} (cópia)". Two people editing the same one: the second gets a 409, and nothing is lost.

## 5. Server

### Tables, in the first migration

```
sites.sites
  + look JSONB NULL             the copy in use. Null: `showcase`. Without the colour, which stays only in `accent`
  + previous_look JSONB NULL    the one of before, with its colour

sites.templates                 the own ones
  id UUID PK · workspace_id · name TEXT 1..60, unique in the account without case
  look JSONB · version BIGINT · created_at · updated_at
```

- Each JSON: an object, with `format` as a number, up to 8 KB, by CHECK. The rest is checked by the API.
- **No foreign key** between the site and a template: it is a copy. No id of who created it.
- **Only additions.**

```json
{ "format": 1,
  "from": { "ready": "showcase" },
  "opening": { "size": "large", "picture": { "source": "portrait" } },
  "home": [ { "block": "search" },
            { "block": "highlights", "size": "first_large", "up_to": 6 },
            { "block": "areas" },
            { "block": "contact" } ],
  "contact_page": { "picture": { "source": "photo", "key": "…" } } }
```

`from` is only for the screen: the ready one, or the `id` and `version` of the own one.

14. **Closed lists.** Every value is an `enum` and an unknown field is refused (422). `key` is a UUID of a photo **chosen for the site of the same account**, checked when saving and passed through the rules of what is public at each reading. A key of another account is the same 422 of one that does not exist.
15. **`format` goes up only when an old arrangement could be read wrong.** The API reads every old one. One that it does not know or cannot read, after going back to a previous version, shows as `showcase`, writes a line in the log without the content when its account opens "Meu site", and **is not overwritten** until the broker, told by the screen that it could not be read, changes the template. A page never fails because of an arrangement.
16. **Permissions of the API:** nothing new in `sites.sites`. In `sites.templates`, none until M2; then `SELECT, INSERT, UPDATE, DELETE`.

### Contract

| Where | Change | |
|---|---|---|
| `SiteContentDto`, so also the preview | `+ look`: the blocks **already solved** by section 3, with the pictures as `SiteImageDto`. Never null, and without `from` nor a name | M1 |
| `MySiteDto` | `+ look` as it was saved, `+ look_name`, `+ has_previous_look`, `+ look_notices` | M1 |
| `GET /api/site/templates` | the ready ones, and the own ones | M1 |
| `PUT /api/site/look` | `version` and one of: `ready`, `template_id` | M1 |
| `POST /api/site/look/undo` | `version` | M1 |
| `POST /api/site/templates`, `PUT`, `DELETE /api/site/templates/{id}` | own ones: name and arrangement; `version` in the last two | M2 |
| `GET /api/site/templates` | `+ unreadable`: the own ones that this version cannot read, which can only be deleted | M2 |
| `GET /api/site/preview` | `ready` or `template_id` | M1, M2 |
| `POST /api/site/preview` | an arrangement that is still being made: nothing is saved | M2 |
| `MySiteDto` | `+ own_template_state`: whether the own one in use is the same, has changed or was deleted. `look_notices` have the code of the property that left | M2 |

- `PUT /api/site` does not change: colour, phrase and WhatsApp go on there.
- The photo of the broker has copies of 160 and 480 px. A large opening needs one of 960 px, when the original has it.
- **The contract is written and generated once, by one person, before the rest of M1.** The first version of the site does not wait for it.

### Erasing, copying and restoring

17. **Erasing the account** erases its templates and the two columns, by `erase-site`. `erase-account.sql` refuses to go on while there is one.
18. **Restore:**
    - **the one that keeps the data of now** brings site and templates as they are now;
    - **the plain one** brings both as in the copy. A template made after it is lost, and one deleted after it is back. Sites come back off, so **nobody sees an old look before the broker**: before turning on, "Meu site" says that the look is of the day of the copy, with the preview;
    - the site never depends on a template that was lost: it has its copy;
    - a photo that is not in the copy follows section 3.
19. **"Baixar meus dados":** nothing. A template is of the account and has no data of a person. **[confirmar]**
20. **Audit:** created, changed, deleted, used and undone, without the name typed.

## 6. Agencies

**The site of an agency is the next project.** Today a site exists only for an individual account, and it shows the profile of one person. Whose name and CRECI go on top in an agency is a question of that project **[confirmar]**. A template is already of the account, so that one starts from here. Until then "Modelos" appears only where there is a site.

## 7. Acceptance criteria

21. The four ready ones and an own one, in the nine colours, at 320, 360, 768 and 1280 px and with text at 200%: axe without failures, no sideways scroll, one `h1`, and headings in order **whatever the order of the blocks.**
22. **What cannot leave:** for every ready one and for 200 arrangements made at random with a fixed seed, each page has name, title, CRECI, the notices, the consent and the links of privacy. A test fails if one of them becomes an option.
23. **What is public does not change:** with every private column filled with a marked text, no public answer has any of the marks, in every template, and the set of data of each property is the same in all.
24. An unknown block, a repeated one, HTML in any field, 8 KB and one byte, a `format` of the future, a key of a photo of another account and one of a property off the site: each is refused, and nothing is saved.
25. Changing the template with the site on: phrase, properties, highlights, address and contact are byte by byte the same; "Voltar ao anterior" gives the JSON of before, and again gives the new one.
26. Deleting the template in use, and changing it: the public JSON does not change.
27. **Each row of section 3,** by the real route, with one test for each: taking the property off the site takes its picture off at the next request. **No home has the same picture of a property twice,** in the four ready ones and in the 200 of criterion 22.
28. A row written by hand with an unknown `format`: the page answers 200 with `showcase`, and the row stays as it was.
29. Account B gets 404 for a template of A in each route; who has no `workspace:write` gets the same refusal of the other routes of "Meu site"; with the switch off, 404.
30. Both restores: a site whose template was lost opens the same; a plain one never comes back on.
31. The table without permission before M2: the API starts, and the test of the permissions says so.

## Decisions

**Approved on 2026-12-26.**

By the product owner:

1. The ready templates come first, and "Criar modelo" right after.
2. Only the broker now. The site of an agency is the **next** project.
3. For now, pictures come only from the photo of the broker and from the photos of their properties.

By the Maestro, on the same day:

4. Four ready templates, with "Vitrine" as the default.
5. Only the home and the picture of the page Contato are arranged. The contact at the end of the home keeps the round photo of the broker. The opening never takes the cover of the first highlight in place of a picture that is missing.
6. Up to 20 own templates for each account.
7. The table of the own templates has no permission for the API until "Criar modelo" exists.
