import { expect, it } from "vitest";
import { amountInWords } from "./amount-in-words";

it.each([
  [0, "zero real"],
  [1, "um centavo"],
  [2, "dois centavos"],
  [10, "dez centavos"],
  [21, "vinte e um centavos"],
  [99, "noventa e nove centavos"],
  [1_00, "um real"],
  [1_01, "um real e um centavo"],
  [2_00, "dois reais"],
  [14_15, "quatorze reais e quinze centavos"],
  [16_17, "dezesseis reais e dezessete centavos"],
  [19_20, "dezenove reais e vinte centavos"],
  [100_00, "cem reais"],
  [101_00, "cento e um reais"],
  [110_00, "cento e dez reais"],
  [199_00, "cento e noventa e nove reais"],
  [200_00, "duzentos reais"],
  [999_00, "novecentos e noventa e nove reais"],
  [1_000_00, "mil reais"],
  [1_000_01, "mil reais e um centavo"],
  [1_001_00, "mil e um reais"],
  [1_021_00, "mil e vinte e um reais"],
  [1_100_00, "mil e cem reais"],
  [1_101_00, "mil cento e um reais"],
  [1_200_00, "mil e duzentos reais"],
  [1_234_56, "mil duzentos e trinta e quatro reais e cinquenta e seis centavos"],
  [2_000_00, "dois mil reais"],
  [9_100_00, "nove mil e cem reais"],
  [21_000_00, "vinte e um mil reais"],
  [100_000_00, "cem mil reais"],
  [101_100_00, "cento e um mil e cem reais"],
  [350_000_00, "trezentos e cinquenta mil reais"],
  [999_999_99, "novecentos e noventa e nove mil novecentos e noventa e nove reais e noventa e nove centavos"],
  [1_000_000_00, "um milhão de reais"],
  [1_000_000_50, "um milhão de reais e cinquenta centavos"],
  [1_000_001_00, "um milhão e um reais"],
  [1_000_100_00, "um milhão e cem reais"],
  [1_001_000_00, "um milhão e mil reais"],
  [1_001_001_00, "um milhão mil e um reais"],
  [1_250_000_00, "um milhão duzentos e cinquenta mil reais"],
  [1_500_000_00, "um milhão e quinhentos mil reais"],
  [1_234_567_00, "um milhão duzentos e trinta e quatro mil quinhentos e sessenta e sete reais"],
  [2_000_000_00, "dois milhões de reais"],
  [100_000_000_00, "cem milhões de reais"],
  [
    999_999_999_99,
    "novecentos e noventa e nove milhões novecentos e noventa e nove mil novecentos e noventa e nove reais e noventa e nove centavos",
  ],
])("writes %i cents in words", (cents, words) => {
  expect(amountInWords(cents)).toBe(words);
});

it.each([null, undefined, -1, 0.5, Number.NaN, 1_000_000_000_00])("writes nothing for %s", (cents) => {
  expect(amountInWords(cents)).toBeUndefined();
});
