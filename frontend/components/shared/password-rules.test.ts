import { describe, expect, it } from "vitest";
import { passwordError } from "./password-rules";

const noSpecial = "Inclua pelo menos um caractere especial, como ! @ # ?";

describe("passwordError", () => {
  it.each(["senhalonga1", "sénhalonga1", "se\u0301nhalonga1", "senha longa 1"])("refuses %s without a special character", (password) => {
    expect(passwordError(password)).toBe(noSpecial);
  });

  it("accepts a long password with a special character", () => {
    expect(passwordError("senhalonga1!")).toBeUndefined();
  });

  it("checks the 10 and 128 limits and the empty value", () => {
    expect(passwordError("")).toBe("Preencha este campo.");
    expect(passwordError("senha123!")).toBe("Use pelo menos 10 caracteres.");
    expect(passwordError("senha1234!")).toBeUndefined();
    expect(passwordError(`!${"a".repeat(127)}`)).toBeUndefined();
    expect(passwordError(`!${"a".repeat(128)}`)).toBe("Use no máximo 128 caracteres.");
  });
});
