import type { Choice, ReadyLook } from "../templates/api";
import { draftBase, ownWord, previewBase, templateWords } from "../templates/words";

type PreviewAddress = {
  // Undefined: the template that the site has.
  choice?: Choice;
  base: string;
  // What comes after the base: "", "/imoveis", "/imoveis/casa-im-0042".
  path: string;
};

const own = new RegExp(`^${ownWord}([0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12})$`);

function choiceOf(word: string): Choice | undefined {
  const id = own.exec(word)?.[1];
  if (id) return { template_id: id };
  const ready = (Object.keys(templateWords) as ReadyLook[]).find((key) => templateWords[key] === word);
  return ready && { ready };
}

// The template goes in the path, so that every link of the site keeps it.
export function readPreviewAddress(pathname: string): PreviewAddress {
  const [word, ...rest] = pathname.slice(previewBase.length + 1).split("/");
  const choice = choiceOf(word);
  const isKnown = choice !== undefined || `${previewBase}/${word}` === draftBase;
  const inside = isKnown ? rest : [word, ...rest];
  return {
    choice,
    base: isKnown ? `${previewBase}/${word}` : previewBase,
    path: inside.filter(Boolean).map((part) => `/${part}`).join(""),
  };
}
