export const stageHeadingId = (stageId: string) => `etapa-${stageId}`;
export const listHeadingId = "lista-de-negocios";

const isShown = (element: HTMLElement) => element.checkVisibility?.() ?? true;

export function focusDeal(id: string, stageId: string, control: "handle" | "mover") {
  const controls = [...document.querySelectorAll<HTMLElement>(`[data-deal="${id}"] [data-control]`)].filter(isShown);
  const target =
    controls.find(({ dataset }) => dataset.control === control) ??
    controls[0] ??
    document.getElementById(stageHeadingId(stageId)) ??
    document.getElementById(listHeadingId);
  target?.focus();
}
