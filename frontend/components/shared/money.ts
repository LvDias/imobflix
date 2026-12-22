export const invalidMoney = "Informe um valor em reais, como 350.000,00.";

export function formatMoney(cents: number) {
  const reais = Math.trunc(cents / 100).toLocaleString("pt-BR");
  return `${reais},${String(cents % 100).padStart(2, "0")}`;
}

export function parseMoney(text: string) {
  const amount = text.replace(/\s/g, "").replace(/^R\$/i, "");
  const pattern = amount.includes(",") ? /^(\d[\d.]*),(\d{0,2})$/ : /^(\d+|[1-9]\d*(?:\.\d{3})+)$/;
  const [, reais, decimals = ""] = pattern.exec(amount) ?? [];
  if (!reais) return undefined;
  const cents = Number(reais.replaceAll(".", "") + decimals.padEnd(2, "0"));
  return Number.isSafeInteger(cents) ? cents : undefined;
}
