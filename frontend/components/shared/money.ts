export const invalidMoney = "Informe um valor em reais, como 350.000,00.";

export function formatMoney(cents: number) {
  const reais = Math.trunc(cents / 100).toLocaleString("pt-BR");
  return `${reais},${String(cents % 100).padStart(2, "0")}`;
}

export function parseMoney(text: string) {
  const amount = text.replace(/\s/g, "").replace(/^R\$/i, "");
  const [, reais, decimals = ""] = /^(\d[\d.]*)(?:,(\d{0,2}))?$/.exec(amount) ?? [];
  if (!reais) return undefined;
  const dotLooksDecimal = !amount.includes(",") && /\.(?!\d{3}$)[^.]*$/.test(reais);
  const cents = Number(reais.replaceAll(".", "") + decimals.padEnd(2, "0"));
  return dotLooksDecimal || !Number.isSafeInteger(cents) ? undefined : cents;
}
