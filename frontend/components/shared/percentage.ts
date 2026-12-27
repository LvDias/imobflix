// 100%, in the unit of parsePercentage: four decimal places, without the comma.
export const wholePercentage = 1_000_000;

export function parsePercentage(text: string) {
  const [, whole, decimals = ""] = /^(\d{1,3})(?:,(\d{1,4}))?\s*%?$/.exec(text.trim()) ?? [];
  return whole === undefined ? undefined : Number(whole + decimals.padEnd(4, "0"));
}

export function formatPercentage(share: number) {
  const decimals = String(share % 10_000).padStart(4, "0").replace(/0+$/, "");
  return `${Math.floor(share / 10_000)}${decimals && `,${decimals}`}`;
}

const two = BigInt(2);
export const divideHalfUp = (dividend: bigint, divisor: bigint) => Number((dividend * two + divisor) / (divisor * two));

export const percentageOf = (percentage: number, cents: number) =>
  divideHalfUp(BigInt(cents) * BigInt(percentage), BigInt(wholePercentage));
