const small = [
  "", "um", "dois", "três", "quatro", "cinco", "seis", "sete", "oito", "nove",
  "dez", "onze", "doze", "treze", "quatorze", "quinze", "dezesseis", "dezessete", "dezoito", "dezenove",
];
const tens = ["", "", "vinte", "trinta", "quarenta", "cinquenta", "sessenta", "setenta", "oitenta", "noventa"];
const hundreds = [
  "", "cento", "duzentos", "trezentos", "quatrocentos", "quinhentos", "seiscentos", "setecentos", "oitocentos", "novecentos",
];

// The same as `MAX_CENTS` of the API.
const maxCents = 99_999_999_999;

function groupInWords(group: number) {
  if (group === 100) return "cem";
  const rest = group % 100;
  const unit = rest < 20 ? rest : rest % 10;
  return [hundreds[(group - rest) / 100], tens[(rest - unit) / 10], small[unit]].filter(Boolean).join(" e ");
}

function wholeInWords(whole: number) {
  const units = whole % 1000;
  const thousands = ((whole - units) / 1000) % 1000;
  const millions = (whole - (whole % 1_000_000)) / 1_000_000;
  const groups = [
    { group: millions, words: `${groupInWords(millions)} ${millions === 1 ? "milhão" : "milhões"}` },
    { group: thousands, words: thousands === 1 ? "mil" : `${groupInWords(thousands)} mil` },
    { group: units, words: groupInWords(units) },
  ].filter(({ group }) => group > 0);
  return groups.reduce((text, { group, words }, index) => {
    if (index === 0) return words;
    const takesAnd = index === groups.length - 1 && (group < 100 || group % 100 === 0);
    return `${text}${takesAnd ? " e " : " "}${words}`;
  }, "");
}

const nameOfReais = (reais: number) => (reais === 1 ? "real" : reais % 1_000_000 === 0 ? "de reais" : "reais");

export function amountInWords(cents: number | null | undefined) {
  if (cents == null || !Number.isInteger(cents) || cents < 0 || cents > maxCents) return;
  if (cents === 0) return "zero real";
  const centavos = cents % 100;
  const reais = (cents - centavos) / 100;
  return [
    reais > 0 && `${wholeInWords(reais)} ${nameOfReais(reais)}`,
    centavos > 0 && `${groupInWords(centavos)} ${centavos === 1 ? "centavo" : "centavos"}`,
  ]
    .filter(Boolean)
    .join(" e ");
}
