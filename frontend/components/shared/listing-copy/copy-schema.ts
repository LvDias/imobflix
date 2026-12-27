import { z } from "zod";
import type { components } from "@/lib/api/schema";

export const limitedText = (max: number) =>
  z
    .string()
    .trim()
    .refine((value) => [...value].length <= max, `Use no máximo ${max.toLocaleString("pt-BR")} caracteres.`);

export const copySchema = z.object({
  title: limitedText(200),
  description: limitedText(5000),
  photos: z.array(z.object({ photo_id: z.string(), is_chosen: z.boolean(), caption: limitedText(120) })),
  is_checked: z.boolean().refine(Boolean, "Marque que você conferiu."),
});

export type CopyValues = z.input<typeof copySchema>;
export type CheckedCopy = z.output<typeof copySchema>;
export type CopyPhoto = components["schemas"]["CatalogueDeskPhotoDto"];

type Copy = { title?: string | null; description?: string | null; photos: CopyPhoto[]; version: number };

export const copyValues = ({ description, photos, title, version }: Copy): CopyValues => ({
  title: title ?? "",
  description: description ?? "",
  // Never chosen before, all of them start marked. One without an image is still being prepared, or failed, and the
  // server refuses it: it has no box to be unmarked.
  photos: photos.map(({ caption, images, is_chosen, photo_id }) => ({
    photo_id,
    is_chosen: images.length > 0 && (is_chosen || version === 0),
    caption: caption ?? "",
  })),
  is_checked: false,
});

// `seenIds`: one without an image, or that did not open, was not offered, and the list goes on telling of it.
export const copyToSave = ({ description, is_checked, photos, title }: CheckedCopy, seenIds: string[]) => ({
  title: title || null,
  description: description || null,
  photos: photos
    .filter(({ is_chosen, photo_id }) => is_chosen && seenIds.includes(photo_id))
    .map(({ caption, photo_id }) => ({ photo_id, caption: caption || null })),
  seen_photo_ids: seenIds,
  is_checked,
});

export const textsOf = ({ description, photos, title }: CheckedCopy) =>
  JSON.stringify([title, description, photos.map(({ caption, is_chosen }) => is_chosen && caption)]);

// What the server found in these texts. With another text it looks again.
export type Finding = { texts: string; message: string };
