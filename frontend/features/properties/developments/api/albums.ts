import type { PhotoAlbum } from "../../record/api/photo-album";
import { developmentKey, developmentsKey, type Development, type FloorPlan } from "./use-developments";

const shared = (id: string) => ({
  recordKey: developmentKey(id),
  alsoShown: [{ queryKey: [...developmentsKey, "list"] }, { queryKey: developmentKey(id), exact: true }],
  one: "imagem" as const,
  many: "imagens" as const,
  captionHelp: "Não escreva nome, telefone nem o número da unidade.",
});

export const developmentAlbum = ({ id, name }: Pick<Development, "id" | "name">): PhotoAlbum => ({
  ...shared(id),
  route: "/api/developments/{id}/photos",
  path: { id },
  photosKey: [...developmentKey(id), "photos"],
  max: 40,
  inPlace: "neste empreendimento",
  ofPlace: "deste empreendimento",
  each: "por empreendimento",
  help: [
    "Fotos e perspectivas do empreendimento. JPG, PNG ou WebP, até 20 MB cada. Até 40 imagens. A primeira é a capa.",
    "Diga na legenda quando for perspectiva ou imagem ilustrativa.",
  ],
  altOf: (position) => `Imagem ${position} de ${name}`,
});

export const floorPlanAlbum = (developmentId: string, { id, name }: Pick<FloorPlan, "id" | "name">): PhotoAlbum => ({
  ...shared(developmentId),
  route: "/api/developments/{id}/floor-plans/{floor_plan_id}/photos",
  path: { id: developmentId, floor_plan_id: id },
  photosKey: [...developmentKey(developmentId), "floor-plans", id, "photos"],
  max: 5,
  inPlace: "nesta planta",
  ofPlace: "desta planta",
  each: "por planta",
  help: [
    "O desenho da planta e fotos dela. A primeira aparece na lista.",
    "JPG, PNG ou WebP, até 20 MB cada. Até 5 imagens.",
  ],
  altOf: (position) => `Planta ${name}, imagem ${position}`,
  opensWhole: true,
});
