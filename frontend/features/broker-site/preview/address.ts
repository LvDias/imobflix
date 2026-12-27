import type { ReadyLook } from "../templates/api";
import { previewBase, templateWords } from "../templates/words";

type PreviewAddress = {
  // Undefined: the template that the site has.
  ready?: ReadyLook;
  base: string;
  // What comes after the base: "", "/imoveis", "/imoveis/casa-im-0042".
  path: string;
};

// The template goes in the path, so that every link of the site keeps it.
export function readPreviewAddress(pathname: string): PreviewAddress {
  const [word, ...rest] = pathname.slice(previewBase.length + 1).split("/");
  const ready = (Object.keys(templateWords) as ReadyLook[]).find((key) => templateWords[key] === word);
  const inside = ready ? rest : [word, ...rest];
  return {
    ready,
    base: ready ? `${previewBase}/${word}` : previewBase,
    path: inside.filter(Boolean).map((part) => `/${part}`).join(""),
  };
}
