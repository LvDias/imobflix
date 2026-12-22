import { describe, expect, it } from "vitest";
import { passwordError } from "./password-rules";

const noSpecial = "Inclua pelo menos um caractere especial, como ! @ # ?";

describe("passwordError", () => {
  it.each(["senhalonga1", "sénhalonga1", "se\u0301nhalonga1", "senha longa 1"])("refuses %s without a special character", (password) => {
    expect(passwordError(password)).toBe(noSpecial);
  });

  it.each(["senhalonga٣", "senhalonga½", "senhalonga\u00a01", "senhalonga\ufeff1"])(
    "does not take another digit or space for a special character in %j, like the backend",
    (password) => expect(passwordError(password)).toBe(noSpecial),
  );

  it.each(["senhalonga1!", "senhalonga_1", "senhalonga€1", "senhalonga🏠1"])("accepts %s, like the backend", (password) => {
    expect(passwordError(password)).toBeUndefined();
  });

  it("counts characters and not UTF-16 units", () => {
    expect(passwordError("senha12🏠")).toBe("Use pelo menos 10 caracteres.");
    expect(passwordError("senha1234🏠")).toBeUndefined();
    expect(passwordError("🏠".repeat(128))).toBeUndefined();
  });

  it("checks the 10 and 128 limits and the empty value", () => {
    expect(passwordError("")).toBe("Preencha este campo.");
    expect(passwordError("senha123!")).toBe("Use pelo menos 10 caracteres.");
    expect(passwordError("senha1234!")).toBeUndefined();
    expect(passwordError(`!${"a".repeat(127)}`)).toBeUndefined();
    expect(passwordError(`!${"a".repeat(128)}`)).toBe("Use no máximo 128 caracteres.");
  });
});
