import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { zodResolver } from "@hookform/resolvers/zod";
import { FormProvider, useForm } from "react-hook-form";
import { expect, test, vi } from "vitest";
import { z } from "zod";
import { isState, notAState } from "@/lib/states";
import { AddressFields } from "./address-fields";

const schema = z.looseObject({ state: z.string().refine((state) => !state || isState(state), notAState) });
const empty = { zip_code: "", street: "", number: "", complement: "", district: "", city: "", state: "" };

function open(start = {}, props: Partial<React.ComponentProps<typeof AddressFields>> = {}) {
  const onSave = vi.fn();
  function Form() {
    const form = useForm({ resolver: zodResolver(schema), defaultValues: { ...empty, ...start } });
    return (
      <FormProvider {...form}>
        <form noValidate onSubmit={form.handleSubmit((values) => onSave(values))}>
          <AddressFields fields={["state", "city"]} {...props} />
          <button>Salvar</button>
        </form>
      </FormProvider>
    );
  }
  render(<Form />);
  return onSave;
}
const state = () => screen.getByRole("combobox", { name: "Estado (UF)" });
const city = () => screen.getByRole("combobox", { name: "Cidade" });
const options = () => screen.queryAllByRole("option").map((option) => option.textContent?.trim());
const save = () => userEvent.click(screen.getByRole("button", { name: "Salvar" }));
const { type, keyboard, click, tab, clear } = userEvent;

test("the state is found by its name or its code, with the keys or a touch", async () => {
  const onSave = open();
  await type(state(), "goi");
  expect(options()).toEqual(["GO – Goiás"]);
  await keyboard("{Enter}");
  expect(state()).toHaveValue("GO");
  expect(onSave).not.toHaveBeenCalled();

  await clear(state());
  await type(state(), "para");
  expect(options()).toEqual(["PA – Pará", "PB – Paraíba", "PR – Paraná"]);
  await keyboard("{ArrowDown}{ArrowDown}");
  expect(state()).toHaveAttribute("aria-activedescendant", screen.getByRole("option", { selected: true }).id);
  await keyboard("{Enter}");
  expect(state()).toHaveValue("PR");

  await click(state());
  expect(options()).toHaveLength(27);
  expect(screen.getByRole("option", { selected: true })).toHaveAccessibleName("PR – Paraná");
  await click(screen.getByRole("option", { name: "SP – São Paulo" }));
  expect(state()).toHaveValue("SP");
  expect(state()).toHaveFocus();
  await save();
  await waitFor(() => expect(onSave).toHaveBeenCalledWith({ ...empty, state: "SP" }));
});

test("a name typed whole becomes the code when the field is left, and what is no state is refused there", async () => {
  const onSave = open();
  await type(state(), "são paulo");
  await tab();
  expect(state()).toHaveValue("SP");

  await clear(state());
  await type(state(), "rio");
  await tab();
  expect(await screen.findByText("Escolha um estado da lista.")).toBeVisible();
  expect(state()).toHaveValue("rio");
  await save();
  expect(onSave).not.toHaveBeenCalled();
  await clear(state());
  await waitFor(() => expect(screen.queryByText("Escolha um estado da lista.")).not.toBeInTheDocument());
  await save();
  await waitFor(() => expect(onSave).toHaveBeenCalledWith(empty));
});

test("a click and the letters change the state that was there", async () => {
  open({ state: "GO" });
  await type(state(), "sp");
  await tab();
  expect(state()).toHaveValue("SP");
});

test("a city asked alone is looked for in the state of the record, which is not written", async () => {
  const onSave = open({}, { fields: ["city"], recordedState: "GO" });
  await type(city(), "bom jesus");
  await waitFor(() => expect(options()).toEqual(["Bom Jesus de Goiás"]));
  await clear(city());
  await type(city(), "ji parana");
  await tab();
  const note = "Ji-Paraná não é uma cidade do estado que está no cadastro (GO). Confira a cidade.";
  expect((await screen.findAllByText(note))[0]).toBeVisible();
  await save();
  await waitFor(() => expect(onSave).toHaveBeenCalledWith({ ...empty, city: "ji parana" }));
});

test("the first Escape closes only the list", async () => {
  open();
  const outside = vi.fn();
  document.addEventListener("keydown", outside);
  await type(state(), "goi{Escape}");
  expect(options()).toEqual([]);
  expect(outside.mock.calls.map(([event]) => event.key)).not.toContain("Escape");
  await keyboard("{Escape}");
  expect(outside.mock.lastCall?.[0].key).toBe("Escape");
  document.removeEventListener("keydown", outside);
});

test("a city brings its state, and says which when the name is of many", async () => {
  open();
  await type(city(), "bom jesus");
  await waitFor(() => expect(options().slice(0, 5)).toEqual(expect.arrayContaining(["Bom Jesus PI", "Bom Jesus RS"])));
  await click(screen.getByRole("option", { name: "Bom Jesus PI" }));
  expect(city()).toHaveValue("Bom Jesus");
  expect(state()).toHaveValue("PI");
});

test("the state that the city brings gives way to who is already typing it", async () => {
  const onSave = open({}, { fields: ["city", "state"] });
  await type(city(), "goiania");
  await tab();
  expect(state()).toHaveFocus();
  await waitFor(() => expect(state()).toHaveValue("GO"));
  await keyboard("GO");
  expect(state()).toHaveValue("GO");
  await keyboard("{Backspace}{Backspace}");
  await type(city(), "{Backspace}a");
  // Now the first letter is there before the city brings anything.
  await tab();
  await keyboard("S");
  await waitFor(() => expect(city()).toHaveValue("Goiânia"));
  await keyboard("P");
  expect(state()).toHaveValue("SP");
  await save();
  await waitFor(() => expect(onSave).toHaveBeenCalledWith({ ...empty, city: "Goiânia", state: "SP" }));
});

test("a city is only of the state chosen, and is written as in the list when the field is left", async () => {
  const onSave = open();
  await type(state(), "GO");
  await type(city(), "goiania");
  await waitFor(() => expect(options()).toEqual(["Goiânia", "Aparecida de Goiânia", "Aragoiânia"]));
  await tab();
  await waitFor(() => expect(city()).toHaveValue("Goiânia"));
  await save();
  await waitFor(() => expect(onSave).toHaveBeenCalledWith({ ...empty, state: "GO", city: "Goiânia" }));
});

test("a city out of the list is saved as it was typed", async () => {
  const onSave = open({ state: "GO" });
  await type(city(), "Vila Inventada");
  await waitFor(() => expect(city()).toHaveAccessibleDescription("Não achamos esta cidade. Você pode usar o que digitou."));
  await keyboard("{Enter}");
  await waitFor(() => expect(onSave).toHaveBeenCalledWith({ ...empty, state: "GO", city: "Vila Inventada" }));
});

test("what is saved opens as it is, and leaving the field without typing changes nothing", async () => {
  const onSave = open({ state: "GO", city: "goiania" });
  await click(city());
  await waitFor(() => expect(options()).toContain("Goiânia"));
  await tab();
  await save();
  await waitFor(() => expect(onSave).toHaveBeenCalledWith({ ...empty, state: "GO", city: "goiania" }));
});

test("another state keeps the city and says that it is not of it", async () => {
  const onSave = open({ state: "GO", city: "Goiânia" });
  await clear(state());
  await type(state(), "SP");
  const note = "Goiânia não é uma cidade do estado escolhido (SP). Confira a cidade ou o estado.";
  await waitFor(() => expect(city()).toHaveAccessibleDescription(note));
  expect(city()).toHaveValue("Goiânia");
  await save();
  await waitFor(() => expect(onSave).toHaveBeenCalledWith({ ...empty, state: "SP", city: "Goiânia" }));
});

test("the cities of the account come first, once, and as the list writes them", async () => {
  const suggestions = { city: [{ name: "trindade", state: "GO" }, { name: "Trindade", state: "GO" }, { name: "Vila Inventada", state: "GO" }, { name: "Santos", state: "SP" }] };
  open({ state: "GO" }, { suggestions });
  await click(city());
  await waitFor(() => expect(options().slice(0, 3)).toEqual(["Trindade", "Vila Inventada", "Goiânia"]));
  expect(options()).toHaveLength(20);
  expect(options().filter((name) => name === "Trindade")).toHaveLength(1);
});

test("a form without the state is not given one", async () => {
  const onSave = open({}, { fields: ["city"] });
  await type(city(), "ji parana");
  await waitFor(() => expect(options()).toEqual(["Ji-Paraná RO"]));
  await keyboard("{Enter}");
  expect(options()).toEqual([]);
  // Nothing is left to choose, so this one is of the form.
  await keyboard("{Enter}");
  await waitFor(() => expect(onSave).toHaveBeenCalledWith({ ...empty, city: "Ji-Paraná" }));
});
