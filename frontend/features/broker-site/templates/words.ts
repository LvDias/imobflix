import type { components } from "@/lib/api/schema";
import type { MySite, ReadyLook, Template } from "./api";

type Schemas = components["schemas"];

// In the address of the preview, before the page: "/meu-site/previa/bairros/contato".
export const templateWords: Record<ReadyLook, string> = {
  showcase: "vitrine",
  portrait: "apresentacao",
  direct: "busca-primeiro",
  districts: "bairros",
};

export const previewBase = "/meu-site/previa";
export const previewOf = (ready: ReadyLook) => `${previewBase}/${templateWords[ready]}`;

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

type Notice = { text: string; link?: { href: string; label: string } };
const profile = { href: "/configuracoes/perfil", label: "Ver perfil" };

export const noticeTexts: Record<MySite["look_notices"][number]["kind"], Notice> = {
  no_portrait: { text: "A sua foto não aparece: o site está sem ela." },
  no_listings: { text: "Os imóveis não aparecem: ainda não há nenhum no site." },
  few_listings: { text: "A busca não aparece: ela começa com 4 imóveis no site." },
  small_first_photo: { text: "O primeiro destaque não fica grande: a foto dele é pequena." },
  no_presentation: { text: "“Sobre você” não aparece: falta a apresentação no seu perfil.", link: profile },
  no_areas: { text: "“Onde atende” não aparece: faltam as cidades e os bairros no seu perfil.", link: profile },
};
