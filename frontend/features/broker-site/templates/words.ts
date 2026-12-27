import type { components } from "@/lib/api/schema";
import type { Choice, MySite, ReadyLook, Template } from "./api";

type Schemas = components["schemas"];

// In the address of the preview, before the page: "/meu-site/previa/bairros/contato".
export const templateWords: Record<ReadyLook, string> = {
  showcase: "vitrine",
  portrait: "apresentacao",
  direct: "busca-primeiro",
  districts: "bairros",
};

export const previewBase = "/meu-site/previa";
// Of an arrangement that is not saved. In another tab nobody knows it, and the same page shows the site as it is.
export const draftBase = `${previewBase}/rascunho`;
// Before the id of an own one: "/meu-site/previa/modelo-<id>".
export const ownWord = "modelo-";
export const previewOf = (choice: Choice) =>
  `${previewBase}/${choice.ready ? templateWords[choice.ready] : `${ownWord}${choice.template_id}`}`;

export const templatesPage = "/meu-site/modelos";
export const saveAsTemplate = `${templatesPage}?novo=do-site`;
export const editTemplate = (id: string) => `${templatesPage}?editar=${id}`;
export const olderVersion = "Seu site usa a versão anterior deste modelo. “Atualizar o site” também põe de volta a cor do modelo.";
export const openingInHighlights = "A imagem da abertura não aparece: ela já está nos destaques.";

const sizes: Record<Schemas["SiteHighlightsSizeDto"], string> = {
  first_large: "primeiro destaque grande",
  equal: "destaques iguais",
  list: "destaques em lista",
};

// For who does not see the drawing.
export function sayDrawing(look: Template["look"]) {
  const highlights = look.home.find(({ block }) => block === "highlights");
  const has = [
    highlights?.block === "highlights" && sizes[highlights.size],
    `${look.contact_page.picture ? "com" : "sem"} imagem na página Contato`,
  ];
  return `${has.filter(Boolean).join(", ")}.`;
}

// Before another choice, or going back, writes over it.
export const sayUnreadable = (shown: string) =>
  `Não deu para ler o modelo salvo no seu site, e por isso ele aparece com o modelo ${shown}. Se você trocar, não dá para voltar ao que estava salvo.`;

type Notice = {
  text: string;
  // When it is known which property it was.
  textOf?: (code: string) => string;
  link?: { href: string; label: string };
};
const profile = { href: "/configuracoes/perfil", label: "Ver perfil" };

export const noticeTexts: Record<MySite["look_notices"][number]["kind"], Notice> = {
  no_portrait: { text: "A sua foto não aparece: o site está sem ela." },
  opening_photo_left: {
    text: "A imagem da abertura não aparece: ela saiu do site.",
    textOf: (code) => `A imagem da abertura não aparece: o imóvel ${code} saiu do site.`,
  },
  contact_photo_left: {
    text: "A imagem da página Contato não aparece: ela saiu do site.",
    textOf: (code) => `A imagem da página Contato não aparece: o imóvel ${code} saiu do site.`,
  },
  opening_in_highlights: { text: openingInHighlights },
  no_listings: { text: "Os imóveis não aparecem: ainda não há nenhum no site." },
  few_listings: { text: "A busca não aparece: ela começa com 4 imóveis no site." },
  small_first_photo: { text: "O primeiro destaque não fica grande: a foto dele é pequena." },
  no_presentation: { text: "“Sobre você” não aparece: falta a apresentação no seu perfil.", link: profile },
  no_areas: { text: "“Onde atende” não aparece: faltam as cidades e os bairros no seu perfil.", link: profile },
};
