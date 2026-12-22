import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { DocumentField } from "./document-field";
import { formatDocument, isValidDocument } from "./document-number";

it.each([
  ["cnpj", "12ABC34501DE35"],
  ["cnpj", "12.abc.345/01de-35"],
  ["cnpj", "00000000E08G12"],
  ["cnpj", "12345678000A08"],
  ["cnpj", " 62.658.737/0001-53 "],
  ["cpf", "529.982.247-25"],
  ["cpf", "52998224725"],
] as const)("accepts the %s %s", (type, value) => {
  expect(isValidDocument(type, value)).toBe(true);
  expect(isValidDocument(type, formatDocument(type, value))).toBe(true);
});

it.each([
  ["cnpj", "00000000000000"],
  ["cnpj", "62658737000154"],
  ["cnpj", "62658737000163"],
  ["cnpj", "12ABC34501DEA5"],
  ["cnpj", "12ÁBC34501DE35"],
  ["cnpj", "52998224725"],
  ["cnpj", ""],
  ["cpf", "52998224724"],
  ["cpf", "52998224735"],
  ["cpf", "11111111111"],
  ["cpf", "5299822472A"],
  ["cpf", "62658737000153"],
  ["cpf", ""],
] as const)("refuses the %s %s", (type, value) => {
  expect(isValidDocument(type, value)).toBe(false);
});

it.each([
  ["cpf", "52998224725", "529.982.247-25"],
  ["cpf", "529", "529"],
  ["cpf", "5299", "529.9"],
  ["cnpj", "12abc34501de35", "12.ABC.345/01DE-35"],
  ["cnpj", "12a", "12.A"],
] as const)("formats the %s %s as %s", (type, value, formatted) => {
  expect(formatDocument(type, value)).toBe(formatted);
});

it("formats a CNPJ with letters while typing, can be erased and keeps the caret in the middle", async () => {
  render(<DocumentField aria-label="CNPJ" documentType="cnpj" />);
  const input = screen.getByLabelText<HTMLInputElement>("CNPJ");
  expect(input).toHaveAttribute("inputmode", "text");
  await userEvent.type(input, "12abc34501de35");
  expect(input).toHaveValue("12.ABC.345/01DE-35");
  await userEvent.type(input, "{Backspace}x", { initialSelectionStart: 5, initialSelectionEnd: 5 });
  expect(input).toHaveValue("12.AXC.345/01DE-35");
  expect(input.selectionStart).toBe(5);
  await userEvent.type(input, "{Backspace>14/}", { initialSelectionStart: 18, initialSelectionEnd: 18 });
  expect(input).toHaveValue("");
});

it("asks for the numeric keypad on a CPF", () => {
  render(<DocumentField aria-label="CPF" documentType="cpf" />);
  expect(screen.getByLabelText("CPF")).toHaveAttribute("inputmode", "numeric");
});
