export const tooLong = (value: string, max: number) =>
  [...value.trim()].length > max ? `Use no máximo ${max.toLocaleString("pt-BR")} caracteres.` : undefined;
