export const invalidDate = "Informe uma data válida.";

const saoPauloDate = new Intl.DateTimeFormat("sv-SE", { timeZone: "America/Sao_Paulo" });

export function businessDate(daysFromToday = 0) {
  const date = new Date(saoPauloDate.format(new Date()));
  date.setUTCDate(date.getUTCDate() + daysFromToday);
  return date.toISOString().slice(0, 10);
}

export const formatDay = (date: string) => date.split("-").reverse().join("/");

export function isValidDate(text: string) {
  if (!/^(?:19|[2-9]\d)\d{2}-\d{2}-\d{2}$/.test(text)) return false;
  const date = new Date(text);
  return !Number.isNaN(date.getTime()) && date.toISOString().startsWith(text);
}
