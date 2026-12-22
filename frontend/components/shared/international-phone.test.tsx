import { useState } from "react";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { formatInternationalPhone, isValidInternationalPhone } from "./international-phone";
import { InternationalPhoneField } from "./international-phone-field";

function setUp(saved = "") {
  const onChange = vi.fn();
  function Phone() {
    const [phone, setPhone] = useState(saved);
    return (
      <InternationalPhoneField
        value={phone}
        onChange={(next) => {
          setPhone(next);
          onChange(next);
        }}
      />
    );
  }
  render(<Phone />);
  return { country: screen.getByLabelText("País"), number: screen.getByLabelText("WhatsApp"), onChange };
}

describe("isValidInternationalPhone", () => {
  it.each([
    ["+5562999990000", true],
    ["+556232000000", true],
    ["+5562899990000", false],
    ["+55629999", false],
    ["+351912345678", true],
    ["+12025550123", true],
    ["+351", false],
    ["+999123456789", false],
    ["+3519123456789012", false],
    ["", false],
  ])("%s is %s", (phone, valid) => expect(isValidInternationalPhone(phone)).toBe(valid));
});

describe("formatInternationalPhone", () => {
  it.each([
    ["+5562999990000", "(62) 99999-0000"],
    ["+351912345678", "+351 912 345 678"],
    ["+12025550123", "+1 202 555 0123"],
  ])("shows %s as %s", (phone, shown) => expect(formatInternationalPhone(phone)).toBe(shown));
});

describe("InternationalPhoneField", () => {
  it("starts with Brasil, then every other country by name", () => {
    const { country } = setUp();
    const names = within(country).getAllByRole("option").map((option) => option.textContent ?? "");
    expect(country).toHaveDisplayValue("Brasil +55");
    expect(names[0]).toBe("Brasil +55");
    expect(names).toContain("Portugal +351");
    expect(names.slice(1)).toEqual(names.slice(1).toSorted((a, b) => a.localeCompare(b, "pt-BR")));
    expect(new Set(names).size).toBe(names.length);
  });

  it("formats a Brazilian number while typing and gives E.164", async () => {
    const { number, onChange } = setUp();
    await userEvent.type(number, "62999990000");
    expect(number).toHaveValue("(62) 99999-0000");
    expect(onChange).toHaveBeenLastCalledWith("+5562999990000");
    await userEvent.clear(number);
    expect(onChange).toHaveBeenLastCalledWith("");
  });

  it("takes only digits for another country and keeps it when the number is erased", async () => {
    const { country, number, onChange } = setUp();
    await userEvent.selectOptions(country, "Portugal +351");
    await userEvent.type(number, "912 34a5-678");
    expect(number).toHaveValue("912345678");
    expect(onChange).toHaveBeenLastCalledWith("+351912345678");
    await userEvent.clear(number);
    expect(country).toHaveDisplayValue("Portugal +351");
  });

  it("keeps the country of a saved number when it is erased", async () => {
    const { country, number } = setUp("+351912345678");
    expect(country).toHaveDisplayValue("Portugal +351");
    expect(number).toHaveValue("912345678");
    await userEvent.clear(number);
    expect(country).toHaveDisplayValue("Portugal +351");
  });

  it.each([
    ["+351 912 345 678", "Portugal +351", "912345678", "+351912345678"],
    ["\u202a+351 912 345 678\u202c", "Portugal +351", "912345678", "+351912345678"],
    ["+1 (202) 555-0123", "Estados Unidos +1", "2025550123", "+12025550123"],
    ["+55 (62) 99999-0000", "Brasil +55", "(62) 99999-0000", "+5562999990000"],
    ["5562999990000", "Brasil +55", "(62) 99999-0000", "+5562999990000"],
  ])("pasting %s picks %s", async (pasted, name, shown, phone) => {
    const { country, number, onChange } = setUp();
    await userEvent.click(number);
    await userEvent.paste(pasted);
    expect(country).toHaveDisplayValue(name);
    expect(number).toHaveValue(shown);
    expect(onChange).toHaveBeenLastCalledWith(phone);
  });

  it("picks the country of a number typed with +", async () => {
    const { country, number } = setUp();
    await userEvent.type(number, "+351912345678");
    expect(country).toHaveDisplayValue("Portugal +351");
    expect(number).toHaveValue("912345678");
  });

  it("keeps a country chosen among those with the same code", async () => {
    const { country, number, onChange } = setUp();
    await userEvent.selectOptions(country, "Canadá +1");
    await userEvent.type(number, "4165550123");
    expect(country).toHaveDisplayValue("Canadá +1");
    expect(onChange).toHaveBeenLastCalledWith("+14165550123");
  });
});
