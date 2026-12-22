import { z } from "zod";

export type Tags = { items: string[]; draft: string };

export const toTags = (items: string[]): Tags => ({ items, draft: "" });

export function isListed({ items, draft }: Tags) {
  return items.some((item) => item.toLowerCase() === draft.trim().toLowerCase());
}

export function tagProblem(tags: Tags) {
  const tag = tags.draft.trim();
  if ([...tag].length > 60) return "Use no máximo 60 caracteres.";
  if (tag && !isListed(tags) && tags.items.length >= 50) return "Adicione no máximo 50 itens.";
}

export function allTags(tags: Tags) {
  const tag = tags.draft.trim();
  return tag && !isListed(tags) ? [...tags.items, tag] : tags.items;
}

export const tagsSchema = z.object({ items: z.array(z.string()), draft: z.string() }).superRefine((tags, context) => {
  const message = tagProblem(tags);
  if (message) context.addIssue({ code: "custom", message });
});
