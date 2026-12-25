import type { InvalidateQueryFilters, QueryKey } from "@tanstack/react-query";
import type { paths } from "@/lib/api/schema";
import { propertiesKey, propertyKey } from "../../shared/api/use-properties";

/** Where some photos are: their address in the API, how many fit, and the words of the screen. */
export type PhotoAlbum = {
  route: Extract<keyof paths, `${string}/photos`>;
  path: { id: string; floor_plan_id?: string };
  // The record that they belong to.
  recordKey: QueryKey;
  photosKey: QueryKey;
  // What else shows the cover or the count.
  alsoShown: InvalidateQueryFilters[];
  max: number;
  one: "foto" | "imagem";
  many: "fotos" | "imagens";
  // "neste imóvel", "deste imóvel" and "por imóvel".
  inPlace: string;
  ofPlace: string;
  each: string;
  help: string[];
  captionHelp: string;
  altOf: (position: number) => string;
  opensWhole?: boolean;
};

export const propertyAlbum = (id: string): PhotoAlbum => ({
  route: "/api/properties/{id}/photos",
  path: { id },
  recordKey: propertyKey(id),
  photosKey: [...propertyKey(id), "photos"],
  alsoShown: [{ queryKey: [...propertiesKey, "list"] }],
  max: 40,
  one: "foto",
  many: "fotos",
  inPlace: "neste imóvel",
  ofPlace: "deste imóvel",
  each: "por imóvel",
  help: [
    "Evite fotos com pessoas, placas de carro ou documentos.",
    "JPG, PNG ou WebP, até 20 MB cada. Até 40 fotos por imóvel. A primeira é a capa.",
  ],
  captionHelp: "Não escreva nome, telefone nem o número do imóvel.",
  altOf: (position) => `Foto ${position}`,
});

export const capitalized = (word: string) => word[0].toUpperCase() + word.slice(1);
