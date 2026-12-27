# Templates of the site (`/meu-site/modelos`)

**Approved on 2026-12-26.** Source: `../site-templates.md`. Uses `phase-2-shared.md` (sheets, 409, lost answers) and the page "Meu site" (`/meu-site`), where the broker prepares the site. Every text waits for review †.

## Purpose

Choose how the site looks by seeing it, and arrange it without being able to break it.

## Vocabulary

"modelo", "parte" (a block), "Usar no meu site", "Voltar ao anterior". Never "template", "layout", "seção", "bloco" nor "tema".

## 1. In "Meu site"

- **First time, step 2 "Aparência"** begins with "Modelo": the four thumbnails, "Vitrine" already chosen. Then colour, photo and phrase, as today. Without "Criar modelo" there.
- **Afterwards, one more closed row,** "Modelo": "Vitrine", with "Trocar". Open: the thumbnail in use, "Trocar modelo", and "Voltar ao anterior" when there is one.
- What is not appearing, under it: "A imagem da página Contato não aparece: o imóvel IM-0042 saiu do site." + "Escolher outra" (M2) or "Ver imóveis".

## 2. "Modelos"

- `h1` "Modelos", "Escolha como o seu site aparece. Seus textos e imóveis não mudam."
- **"Prontos"** and, from M2, **"Seus modelos"** with "Criar modelo" (`Plus`).
- **Thumbnail:** a small drawing of the home on the phone, made from the arrangement itself, with its parts and the colour. So own ones have theirs too, and it never shows a wrong picture. The name under it. In use: "No seu site" with `CircleCheck`.
- Two in a row at 360 px, four from `lg`. Touching one opens the preview. Nothing changes by touching.

**Preview,** the whole screen, with the real pages and the own data: a bar on top, "Prévia: Apresentação. Só você vê.", "Celular" and "Computador" (from `lg`), "Usar no meu site" and "Fechar". The links go on inside it, and the form sends nothing.

- **"Usar no meu site",** site off: at once. Site on, `ConfirmDialog`: "Usar este modelo agora?", "O seu site está no ar e muda para quem abrir a partir de agora. Seus textos e imóveis ficam iguais.", "Usar agora".
- Toast "Modelo trocado." with "Voltar ao anterior". The same button stays in the row "Modelo".

## 3. "Criar modelo" (M2)

`FormSteps`, one thing on each screen, with "Voltar" and "Continuar". The thumbnail stays beside, or on top at 360 px, and changes with each choice. "Ver prévia" in every step. Nothing goes to the site until the end.

1. **"De onde começar?"** The thumbnails, ready ones and own ones.
2. **"O que aparece?"** One row for each part, with a switch and one line of help: "Busca", "Destaques", "Sobre você", "Onde atende". Under them, without a switch: "Sempre aparecem: seu nome e CRECI, o contato e os avisos."
3. **"Em que ordem?"** The same parts, each with "Subir" and "Descer". Dragging is a second way, from `md`. "Abertura" is on top, without buttons: "Fica sempre no começo."
4. **"Tamanho dos destaques":** "O primeiro grande", "Todos iguais", "Em lista", each with a drawing; "Quantos": 3 or 6. Not shown without "Destaques".
5. **"Cor e imagens":** the nine colours. "Imagem da abertura" and "Imagem da página Contato": "Minha foto", "Capa do primeiro destaque", "Escolher de um imóvel", "Sem imagem". The third opens the photos of the properties that are on the site. "Se o imóvel sair do site, a imagem sai junto." With "Destaques" on, the opening does not offer "Capa do primeiro destaque", which would appear twice. When "Destaques" is turned on afterwards, a line says what stopped appearing: "A imagem da abertura não aparece: ela já está nos destaques."
6. **"Nome do modelo":** "Só você vê este nome.", from 1 to 60. "Salvar modelo".

After saving: "Modelo salvo.", "Usar no meu site" and "Agora não".

- Leaving with something changed: the question of today, "Descartar o que você mudou?".
- Editing opens the list of the steps, each with what it has now: only the one touched is opened.

**"Mais ações" of an own one:** "Editar", "Duplicar", "Apagar".

- **"Apagar",** `ConfirmDialog`: "Apagar o modelo {nome}?", "Não dá para desfazer.", "Apagar". In use: "O seu site continua como está. Não dá para desfazer."
- Changed, and the site has the one of before: "Seu site usa a versão anterior." + "Atualizar o site", with the same question of "Usar no meu site".
- In use and deleted: the row says "Modelo próprio, já apagado da lista" + "Salvar como modelo". One that is there and cannot be read: "Modelo próprio, que não deu para ler", with the same button.

## After a restore

The block of the state says it for the whole site (`my-site.md`, section 2): "O site foi desligado porque o Imobflix voltou para uma cópia de segurança. Confira os dados e os imóveis antes de ligar de novo." There is no sentence only for the template, and no day: it is not stored.

## States

| State | What appears |
|---|---|
| Loading | four thumbnails in grey, after 200 ms |
| Reading failed | "Não foi possível carregar os modelos." + "Tentar novamente" |
| The saved one cannot be read | above the thumbnails and in the row "Modelo": "Não deu para ler o modelo salvo no seu site, e por isso ele aparece com o modelo Vitrine. Se você trocar, não dá para voltar ao que estava salvo." † |
| No own one | "Você ainda não criou um modelo.", "Comece de um pronto e mude o que quiser.", "Criar modelo" |
| An own one that cannot be read | its name, "Não deu para ler este modelo. Você só pode apagar." + "Apagar" |
| 20 own ones | "Você já tem 20 modelos. Apague um para criar outro." |
| Repeated name | "Você já tem um modelo com este nome." |
| 409 | the shared text and "Recarregar"; what was changed stays on the screen |
| Changing without an answer | "Não deu para confirmar se o modelo foi trocado. Confira antes de repetir." and the site is read again |
| Saving without an answer | "Não deu para confirmar se o modelo foi salvo. Confira na lista antes de repetir." |
| A photo that left meanwhile | "Esta foto saiu do site. Escolha outra." |

## Keyboard and screen readers

- Thumbnails are buttons with the name and what the template has: "Vitrine: primeiro destaque grande, com imagem na página Contato. No seu site." The drawing is hidden from them.
- "Subir" and "Descer" have the name of the part, keep the focus, and say the new place: "Busca, 2 de 5". The first has no "Subir" and the last no "Descer".
- A step begins with the focus on its title. The preview opens with the focus on its bar, and closing it gives the focus back to the thumbnail.
- Each target has 44 px. At 320 px with text at 200%, the thumbnails are one in a row.

## What M2 does in another way

- **"O que aparece?"** has a checkbox in each row: the app has no switch.
- **Only "Subir" and "Descer":** dragging would need a new dependency.
- **Targets** have 44 px on a phone and 36 px from `md`, as in the rest of the app. "Subir" and "Descer" have 44 px always.
- **"Ver imóveis"** goes to "Imóveis no site", in "Meu site", and appears when it is known which property left.
- **"Escolher outra"** opens "Editar modelo". When the own one was deleted, it opens "Salvar como modelo", with what the site has.
- **Changed in another tab,** "Recarregar" takes the newer template and puts back only what was changed here. If it was deleted: "Este modelo foi apagado. Se você salvar, ele vira um modelo novo." If it is there and cannot be read any more: "Não deu para ler como este modelo está agora. Se você salvar, ele vira um modelo novo."
- **A link of the preview of a draft, opened in another tab,** shows the same page of the site as it is: the arrangement is only in the tab of the form.
- **A photo of a property taken off the site** does not come back by itself when the property is chosen again (`../site-templates.md`, section 3).
- **"Modelos" and the row** say "Seu site usa a versão anterior deste modelo. “Atualizar o site” também põe de volta a cor do modelo." The server does not keep the colour that was copied, so this also appears when the template has only another name and the site has another colour.
