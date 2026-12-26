# Ajuda com IA: asking

API: `../../conventions/assistant.md`, "The answer by lines". Code: `frontend/features/assistant`.

- `use-chat.ts` holds the conversation in use, above the sheet: closing the sheet, or changing page, does not stop the answer. With the sheet closed and nothing being answered, what was read is dropped and asked again on opening; the text being typed stays until the page is reloaded.
- Each answer goes under its question (`answer_to`). What the server stored wins over what the page saw arriving.
- "Parar" takes the place of "Enviar", in the same button. The part that came stays, with "A resposta foi interrompida."; stopped, or left for another conversation, before the question was stored, the question goes back to the field, above what was typed meanwhile.
- An error gives the question back to the field, unless something else was typed there. The daily and monthly limits and a conversation too long take the place of the field; they are tried again when the sheet closes and opens.
- **A lost answer:** each question has an `action_id`. The same question in the same conversation repeats it, by "Tentar novamente" or by "Enviar", until `started`, or until the API says what became of it (`answer_in_progress`, `conflict`, `not_found`, or an error line). Any other error keeps it, as 5xx and too many attempts: the question may have been stored the first time. Stopping, changing the text or the conversation makes another one. Without any answer: "A resposta não chegou. Verifique sua conexão e toque em Tentar novamente: isso não conta outra pergunta." †
- `answer_in_progress` shows the text of the server, "A pergunta já chegou, mas ainda não tem resposta. Veja em Conversas em alguns minutos. Se a resposta não aparecer, pergunte de novo: vai contar como outra pergunta." †, without "Tentar novamente" and without giving the question back to the field. The conversations are read again.
- **"Desligar" and the personal finance, without an answer** (none, or an error of the server): the state is read at that moment. As asked: the usual success. If not, a notice that stays: "Não deu para confirmar se a Ajuda com IA foi desligada. Confira em Ajuda com IA antes de repetir." † ("deixou de ler o seu financeiro pessoal", "passou a ler o seu financeiro pessoal").
- `conflict` and `not_found` read the state again: the screen then says that the chat was turned off, or that the conversation closed.
- The answer draws only the marks of the guide (`answer-text.tsx`). Only `links` are links.
- Enter sends with a mouse, and breaks the line on a touch screen.
- Under 600 px of visible height the whole sheet scrolls and only "Enviar" stays fixed. `use-visible-area.ts` measures it, because the keyboard of the iPhone does not make the page smaller. When it opens, the sheet goes to the end again, where the field is. Who is reading further up keeps about the same place, also when the phone turns.
- `data-not-copied` keeps what was read out of the copy of a page that stopped; the text being typed, and a question the server did not store yet, are copied.
- "Plano e uso" shows the owner `used_percent` while the chat is on, with the day it starts again ("Recomeça em"; "Volta em" only at 100%) and no money.

Known limits: "Tentar novamente" after `started` stores the question again; reloading the page loses the id of a lost question; when the connection falls after the question was stored and before its first line, the API stops and stores no answer, so "Tentar novamente" gets `answer_in_progress`, the answer never comes, and asking again counts as another question; an answer that is cut with the sheet closed shows only the question on opening. Files come with A6.
