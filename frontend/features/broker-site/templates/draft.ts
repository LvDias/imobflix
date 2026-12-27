import { z } from "zod";
import type { components } from "@/lib/api/schema";
import type { Draft, OwnTemplate } from "./api";

type Schemas = components["schemas"];
type Look = Schemas["SiteArrangementDto"];
type Block = Look["home"][number];

const parts = ["search", "highlights", "about", "areas", "contact"] as const;
export type Part = (typeof parts)[number];
export const partNames: Record<Part, string> = {
  search: "Busca",
  highlights: "Destaques",
  about: "Sobre você",
  areas: "Onde atende",
  contact: "Contato",
};

export const accentNames: Record<OwnTemplate["accent"], string> = {
  black: "Preto",
  gray: "Cinza",
  red: "Vermelho",
  orange: "Laranja",
  mustard: "Mostarda",
  green: "Verde",
  blue: "Azul",
  purple: "Roxo",
  pink: "Rosa",
};
export const sizeNames: Record<Schemas["SiteHighlightsSizeDto"], string> = {
  first_large: "O primeiro grande",
  equal: "Todos iguais",
  list: "Em lista",
};

const keys = <Key extends string>(names: Record<Key, string>) => Object.keys(names) as [Key, ...Key[]];
const picture = z.enum(["portrait", "first_highlight", "photo", "none"]);
export const maxName = 60;

export const templateSchema = z
  .object({
    // The key of the template that it begins from.
    start: z.string(),
    opening_size: z.enum(["large", "small"]),
    // All of them, so that one that is turned on again has its place.
    order: z.array(z.enum(parts)),
    hidden: z.array(z.enum(parts)),
    size: z.enum(keys(sizeNames)),
    up_to: z.enum(["3", "6"]),
    accent: z.enum(keys(accentNames)),
    opening_picture: picture,
    opening_key: z.string(),
    contact_picture: picture,
    contact_key: z.string(),
    name: z.string(),
  })
  .superRefine((values, context) => {
    const refuse = (field: keyof typeof values, message: string) => context.addIssue({ code: "custom", path: [field], message });
    if (values.opening_picture === "photo" && !values.opening_key) refuse("opening_picture", "Escolha uma foto.");
    if (values.contact_picture === "photo" && !values.contact_key) refuse("contact_picture", "Escolha uma foto.");
    const length = [...values.name.trim()].length;
    if (!length) refuse("name", "Dê um nome ao modelo.");
    if (length > maxName) refuse("name", `Use no máximo ${maxName} caracteres.`);
  });

export type TemplateValues = z.infer<typeof templateSchema>;

const sourceOf = (chosen: Look["opening"]["picture"]) => ({
  picture: chosen?.source ?? ("none" as const),
  key: chosen?.source === "photo" ? chosen.key : "",
});

export function toValues(look: Look, accent: OwnTemplate["accent"], name = "", start = ""): TemplateValues {
  const shown = look.home.map(({ block }) => block);
  const hidden = parts.filter((part) => !shown.includes(part));
  const highlights = look.home.find((block): block is Extract<Block, { block: "highlights" }> => block.block === "highlights");
  const contact = shown.indexOf("contact");
  const opening = sourceOf(look.opening.picture);
  const page = sourceOf(look.contact_page.picture);
  return {
    start,
    opening_size: look.opening.size,
    // One that is turned on goes before the contact, which ends the page of every ready one.
    order: [...shown.slice(0, contact), ...hidden, ...shown.slice(contact)],
    hidden,
    size: highlights?.size ?? "first_large",
    up_to: highlights?.up_to === 3 ? "3" : "6",
    accent,
    opening_picture: opening.picture,
    opening_key: opening.key,
    contact_picture: page.picture,
    contact_key: page.key,
    name,
  };
}

const isSame = (one: string | string[], other: string | string[]) => String(one) === String(other);

// Each one is changed as a whole: a photo and its source.
const together: (keyof TemplateValues)[][] = [
  ["opening_picture", "opening_key"],
  ["contact_picture", "contact_key"],
];

// The newer template, with only what was changed here since `before`.
export function withChanges(theirs: TemplateValues, before: TemplateValues, mine: TemplateValues): TemplateValues {
  const names = Object.keys(mine) as (keyof TemplateValues)[];
  const isChanged = (name: keyof TemplateValues) => !isSame(mine[name], before[name]);
  const kept = names.filter((name) => (together.find((group) => group.includes(name)) ?? [name]).some(isChanged));
  // Part by part: turning one off here does not turn on again what was turned off there.
  const hidden = parts.filter((part) => {
    const isMine = mine.hidden.includes(part) !== before.hidden.includes(part);
    return (isMine ? mine : theirs).hidden.includes(part);
  });
  return { ...theirs, ...Object.fromEntries(kept.map((name) => [name, mine[name]])), hidden };
}

export const shownParts = ({ order, hidden }: Pick<TemplateValues, "order" | "hidden">) => order.filter((part) => !hidden.includes(part));

function toPicture(source: TemplateValues["opening_picture"], key: string): Look["opening"]["picture"] {
  if (source === "none") return null;
  if (source !== "photo") return { source };
  // Nothing was chosen yet.
  return key ? { source, key } : null;
}

export function toDraft(values: TemplateValues): Draft {
  const home = shownParts(values).map(
    (block): Block => (block === "highlights" ? { block, size: values.size, up_to: Number(values.up_to) } : { block }),
  );
  return {
    accent: values.accent,
    look: {
      opening: { size: values.opening_size, picture: toPicture(values.opening_picture, values.opening_key) },
      home,
      contact_page: { picture: toPicture(values.contact_picture, values.contact_key) },
    },
  };
}

// The place of a part among the ones that appear, one up or one down.
export function move(values: Pick<TemplateValues, "order" | "hidden">, part: Part, by: 1 | -1): Part[] {
  const shown = shownParts(values);
  const other = shown[shown.indexOf(part) + by];
  if (!other) return values.order;
  return values.order.map((one) => (one === part ? other : one === other ? part : one));
}

export function copyName(name: string) {
  const end = " (cópia)";
  return `${[...name].slice(0, maxName - end.length).join("").trimEnd()}${end}`;
}
