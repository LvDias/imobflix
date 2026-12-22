const dayFormat = new Intl.DateTimeFormat("pt-BR", {
  timeZone: "America/Sao_Paulo",
  day: "2-digit",
  month: "2-digit",
  year: "numeric",
});

export const formatDay = (iso: string) => dayFormat.format(Date.parse(iso));

const hour = 3_600_000;

export function lastUse(iso: string, now = Date.now()) {
  const time = Date.parse(iso);
  if (now - time < hour) return "Usada há menos de 1 hora";
  const day = dayFormat.format(time);
  if (day === dayFormat.format(now)) return "Usada hoje";
  if (day === dayFormat.format(now - 24 * hour)) return "Usada ontem";
  return `Usada em ${day}`;
}
