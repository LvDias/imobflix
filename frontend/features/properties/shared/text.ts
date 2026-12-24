export const tooLong = (value: string, max: number) =>
  [...value.trim()].length > max ? `Use no máximo ${max.toLocaleString("pt-BR")} caracteres.` : undefined;

export const searchRefusal = "Aqui não dá para buscar por CPF ou CNPJ. Para buscar pelo código, digite IM-0042.";
