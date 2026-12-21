import { expect, it } from "vitest";
import { tooManyAttempts } from "./messages";

it("rounds the wait up to whole minutes", () => {
  expect(tooManyAttempts()).toBe("Muitas tentativas. Aguarde um pouco e tente de novo.");
  expect(tooManyAttempts(20)).toBe("Muitas tentativas. Tente de novo em 1 minuto.");
  expect(tooManyAttempts(61)).toBe("Muitas tentativas. Tente de novo em 2 minutos.");
});
