# The logo of the account on the photos

**Status, 2026-12-28: written with its code, not compiled nor run yet.** Asked by the product owner: the photos carry the logo of the broker or of the agency, and when the logo changes, the old photos change too. On by itself, without a variable.

Marks: **[B]** in the request. **[R]** our choice, for Luan to confirm. **†** a text that waits for his reading.

## Criteria

1. **One logo for each account [B]:** of the broker in an individual account, of the agency in an agency. No option of corner, size or opacity.
2. **Who changes it** is who changes the settings of the account (`workspace:write`). Who reads the properties (`property:read`) sees it. In an agency it needs `AGENCY_PROPERTIES_ENABLED`, as the properties. The assistant and another account never reach it.
3. **Which photos:** every one of a property and of a development, old and new. Never one of a floor plan, because it would cover the numbers. Without a logo, a photo is as before.
4. **Where:** bottom right corner, with a margin of 3% of the width, inside a box of 22% of the width by 14% of the height, keeping its proportion, 85% opaque. What is transparent in a PNG or WebP stays transparent. It is never enlarged beyond its own pixels: in the largest photo the box is 422 pixels wide, so the page asks for a logo of at least 500 †. In a tiny or very wide photo it gets smaller, and never leaves the photo.
5. **The original is never touched.** The versions are made again from it, so changing the logo does not leave the old one under the new one.
6. **The file sent:** JPG, PNG or WebP by its content, up to 5 MB and 64 MB open (4096 by 4096), one opened at a time in the whole API. Only a PNG made from its pixels is kept, of at most 512 by 512 and without the metadata of the file. The one that was sent is not kept.
7. **Changing it** carries the version on the screen, and an old one is 409. It is audited, with who changed and never the picture. The file of the previous logo is erased after the change is recorded.
8. **Removing it** counts as a change: the photos are made again without it.
9. **Old photos are made again one at a time,** by the job that prepares the photos, always after the ones just sent. When several accounts wait, any of them may be the next at each photo, so one with thousands does not hold the others. Until its turn a photo stays on the screen as it was, also on the site and in the catalogue.
10. **A second change while the first runs** ends with the last logo on every photo. A photo sent while the logo changes, too. Who ends late never puts an older logo over a newer one.
11. **A photo that cannot be made again** (its original is missing, it breaks the decoder, it stopped the API three times, or the kept logo does not open) stays on the screen as it was and goes from the count of the ones that wait to the one of the ones that failed. The page says "3 fotos não puderam ser atualizadas e continuam como estavam." † or "1 foto não pôde ser atualizada e continua como estava." † The next change of logo tries it again. The storage being down is not the fault of the photo: it waits from 1 minute to 1 hour, by how long it has been tried, does not count as a try, and the job rests 2 seconds before the next one.
12. **Names of files:** `{width}.webp` without a logo ever saved, and `{width}-{version of the logo}.webp` after one, so nobody gets an old picture by a new address. The hourly cleanup erases the old ones, from 1 hour after the row says the new ones: an address lasts 10 minutes, and a page that is open still shows them. It never takes one that is shown or being made.
13. **Space:** a photo made again counts by its new size and is never refused for lack of space of the account, because the old versions leave in 1 to 2 hours. Both are on the disk meanwhile, so with less than 25% of it free no old photo is made again, and what people send goes on. The limit of 6 MB for the versions of a photo stays. The logo itself, at most 1 MB, is not counted.
14. **A photo that goes to another account** with a broker who leaves an agency never takes the logo of the agency. With a logo in its versions, only the original goes, and it is prepared there, with the logo of the new account or none.
15. **Closing the account** erases the logo with the rest. The file that the holder downloads does not have it, as no file. Joining two customers does not touch it. After a restore the logo is as it is now, as the photos.
16. **The count:** `photos_total` has the ready photos that the screen can show (without the removed properties and developments, and without floor plans). `photos_waiting` has the ones among them whose turn is still to come, and `photos_failed` the ones of criterion 11.

## Routes

| Route | What |
|---|---|
| `GET /api/photo-logo` | the logo, its version, whether this person changes it, and the three counts |
| `PUT /api/photo-logo?version=N` | the bytes of the picture. Answers the same |
| `DELETE /api/photo-logo?version=N` | without a logo already, changes nothing. Answers the same |

422 with the field `logo`: "A logo precisa ser um arquivo JPG, PNG ou WebP." †, "A logo passa de 5 MB. Envie uma versão menor." †, "A logo é grande demais. Envie uma versão menor." †, "Não foi possível ler esta logo. Envie outro arquivo." †

## Known limits

- The site lets a browser keep a photo for up to 1 hour (`broker-site.md`, 36), so who already saw it may see the old logo until then. New visitors get the new one at once.
- An account with thousands of photos takes a while: one photo at a time in the whole API.
