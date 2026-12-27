# Texts of the ad, by channel

The broker keeps one text of a property for each place where it is announced by hand, a portal, Instagram and WhatsApp, and copies it. Switched off by `AD_TEXTS_ENABLED`. Owner's idea 11 of the list of next features. Texts marked † wait for the owner to read them; **[confirmar]** waits for a lawyer or for an official source.

**Out of it:** writing by artificial intelligence, publishing in a channel by itself, images, hashtags suggested, and the text of the broker's site, which is edited only in Meu site (`broker-site.md`). Nothing here reads or writes it, and no text of here goes to the site.

## Limits of each channel

Read on 2026-12-27. None of these pages has a date.

| Channel | Limit kept here | Source |
|---|---|---|
| Portal | up to 3,000 characters, and a warning under 50 | Grupo OLX (ZAP, Viva Real), field `Description` of VRSync: "entre 50 e 3.000 caracteres", without HTML. https://developers.grupozap.com/feeds/vrsync/elements/details.html. It is the rule of the file; the one of the form that a person fills in, and the ones of other portals **[confirmar]** |
| Instagram | up to 2,200 characters, and a warning over 30 hashtags or 20 mentions | "Maximum 2200 characters, 30 hashtags, and 20 @ tags". https://developers.facebook.com/docs/instagram-platform/instagram-graph-api/reference/ig-user/media. It is the rule of the API; the app, and how it counts an emoji **[confirmar]** |
| WhatsApp | up to 4,096 characters | "Maximum 4096 characters". https://developers.facebook.com/documentation/business-messaging/whatsapp/messages/text-messages/. It is the rule of the API; the app **[confirmar]** |

A character is one code point, as in every other text of the product.

## Criteria

**The texts**

1. In the record of a property, under "O imóvel", the row **"Textos do anúncio"** † has "Portal", "Instagram" and "WhatsApp", each with its text, its warnings, "Copiar texto do portal" † and "Editar". Without a text, "Criar texto" †. While the property is being read again, or when that failed, neither button works: a text starts only from the property as it is now. A failure says so in the row, with "Tentar novamente".
2. A new text starts from the data of the property: the same list of public fields of "Enviar no WhatsApp" (`text-to-send.ts`), signed with the name and the CRECI of who writes. The description is not in it, because a person writes it freely. Nothing is saved before "Salvar".
3. The form shows how many characters there are and the limit. "Começar de novo com os dados do imóvel" † writes the start again over what is there, and "Desfazer" † brings that back, until the person types again.
4. Over the limit, or empty, the API refuses it (422) and the form keeps what was typed.
5. **Only what was saved is copied,** so the search of 7 always came before. The text is in full on the page and can be selected.
6. Copying writes in the clipboard inside the touch itself, without waiting for anything: Safari on an iPhone refuses it otherwise. When the browser refuses, "Não foi possível copiar. Selecione o texto e copie."

**Warnings.** They never stop saving nor copying. The API works them out at each reading, with the property of that moment, and each one has the piece of the text it is about.

7. **What may be private:** the search of the site (`broker-site.md`, 20): phone, e-mail, CPF or CNPJ, and the CEP, the street, the number, the condominium, the block and the unit of the property. **It does not find** the name of the owner, as there, nor the registry number, the complement, the floor, the reference points and the private notes.
8. **A price that is not of the property:** an amount in R$, also "R$ 450 mil" and "R$ 1,2 milhão", that is not today's price, rent, condominium fee, IPTU or monthly total. A down payment is warned too. **Limit:** an amount without "R$" is not found.
9. **A delivery date:** "entrega", "chaves", "conclusão" or "previsão" with a month or a year right after. An offer binds who makes it (CDC, art. 30 and 35).
10. **Words that promise a gain,** such as "valorização", "lucro", "renda garantida" and "sem risco" (CDC, art. 37, § 1º), and **words that leave people out,** such as "somente casais", "não aceita crianças" and "boa aparência" (CDC, art. 37, § 2º: "a publicidade discriminatória de qualquer natureza"). https://www.planalto.gov.br/ccivil_03/leis/l8078compilado.htm. The two lists are ours **[confirmar]**, and miss what is said in another way.
11. **No CRECI:** the word without a number after it, or not there. Lei 6.530/1978, art. 20, IV, forbids an ad that does not mention the registration number: https://www.planalto.gov.br/ccivil_03/leis/l6530.htm. It does not check whose number it is, nor the form that the council asks for **[confirmar]**.
12. The ones of the channel, in the table above.

**When the property or the text changed**

13. **The property changed after the text** (what the site may show of it, purpose, situation or description): "O imóvel mudou depois deste texto. Confira antes de copiar." † Saving it again, changed or not, says that it was checked. **Limit:** a version that adds a field to that list shows it once in every text.
14. The text of each channel has its own version. In two tabs the second one gets 409 `conflict`, and so does who saves over a property that changed after the form opened. "Recarregar" keeps what was typed, and shows the text that is saved now.
15. **A lost answer:** the same text sent again, for the same data of the property, answers with success and writes nothing.
15a. **Removing:** "Apagar texto" † asks first, and then the text is gone for good, from the database too. The version that was read goes with it: 409 `conflict` when somebody else saved another one. Sent again after a lost answer, it answers with success. What an old tab still has never goes over a text written after the removal.

**Who**

16. Reading asks for `property:read` and writing for `property:write` too. In an agency, only who sees the whole record reads and writes the texts (the captor, and who manages the account); who sees the overview gets 404 to read and 403 to write. Removing asks for the same as writing. Of a property that is leaving with its broker, removed or erased, nobody writes.
17. Off, or with `PROPERTIES_ENABLED` off, the routes answer 404 and the row does not exist. What was saved stays, and is still erased by 19 to 22. `/api/me` says `ad_texts_enabled` only when it is on.
18. The audit says who, which channel and when, and never the text. **The captor gets no notice when somebody else writes or removes a text:** it changes no data of the property. The assistant does not reach the routes.

**The data**

19. **Export to the owner of the property:** not included, as the texts of the site **[confirmar]**.
20. **Erasure:** erased with the data of the property when nobody else owns it. With another owner it stays, and is one of the texts to be reviewed by hand. The screen that confirms it names them among what goes, while the texts are on. With `AD_TEXTS_ENABLED` turned off after some were saved, they are erased all the same and the screen does not name them. Merging customers changes nothing.
21. **Departure:** the texts do not go with the broker, as the ones of the site; they stay with the original of the agency and are erased with it by the term. **Closing the account** erases them. A removed property keeps them, and brings them back when restored.
22. **Restore:** the texts are the ones of the backup, so one that was corrected since comes back as it was. One that was removed since stays removed, and one of a property that was erased since does not come back. **By `backup.md`, both come back:** a removed one until the person removes it again, and one of an erased property until its owner is erased again (step 8 there).

## What was decided here, for the owner to read

- Three channels, one text each. Another portal with another text is another request.
- Warnings are never a reason to refuse: in the site there is a checkbox, because the product publishes it; here the broker does.
- The authorization to announce is not repeated here: its row and "Enviar no WhatsApp" already say it.

## Every new text, for the owner to read

All of them wait: †. `Portal` stands for the three channels, and “…” for the piece of the text.

| Where | Text † |
|---|---|
| Row of the property | "Textos do anúncio" † · closed: "1 texto", "2 textos" †, and "O imóvel mudou" † before them |
| In each channel | "Nenhum texto ainda." † · "Criar texto" † (read aloud: "Criar texto para Portal" †) · "Editar" (read aloud: "Editar texto: Portal" †) |
| Removing | "Apagar texto" † (read aloud: "Apagar texto de Portal" †) · "Apagando…" † · "Apagar o texto de Portal?" † · "Ele sai do Imobflix e não pode ser restaurado. O que você já publicou continua lá." † · "Texto apagado." † · "Não deu para confirmar se o texto foi apagado." † and "confira o texto antes de repetir" † |
| Property not read again | "Não foi possível atualizar o imóvel. Tente de novo para escrever." † |
| Erasing a customer | "textos do anúncio" †, in the list that starts with "Sai:" |
| Copy | "Copiar texto do portal" † · "Copiar texto do Instagram" † · "Copiar texto do WhatsApp" † |
| Reading failed | "Não foi possível carregar os textos do anúncio." † · "Não foi possível atualizar os textos do anúncio." † |
| Form | "Texto do anúncio: Portal" † · "Texto para Portal" † · "120 de 3.000 caracteres" † · "Começar de novo com os dados do imóvel" † · "Desfazer" † · "Texto salvo agora" † · "Escreva o texto." † |
| After saving | "Texto salvo." † · "Texto salvo. Confira os avisos antes de copiar." † |
| Refused by the API | "Este imóvel foi removido ou ficou sem os dados do proprietário." † |
| Warning: property changed | "O imóvel mudou depois deste texto. Confira antes de copiar." † |
| Warning: private data | "Parece ter telefone “…”. Confira se pode sair no anúncio." † (the names of the data are the ones of the site) |
| Warning: price | "Cita um valor que não está na ficha do imóvel: “…”. Confira se o preço mudou." † |
| Warning: delivery | "Cita uma data de entrega: “…”. O que o anúncio promete pode ser cobrado de você." † |
| Warning: gain | "Pode prometer ganho: “…”. Só escreva o que você consegue provar." † |
| Warning: people | "Pode deixar pessoas de fora: “…”. Descreva o imóvel, e não quem pode morar nele." † |
| Warning: CRECI | "Falta o número do seu CRECI. Ele é obrigatório em todo anúncio." † |
| Warning: portal | "Portais podem recusar um texto com menos de 50 caracteres." † |
| Warning: Instagram | "O Instagram aceita até 30 hashtags por publicação." † · "O Instagram aceita até 20 menções com @ por publicação." † |
| Auditoria | "Texto de anúncio" † |
