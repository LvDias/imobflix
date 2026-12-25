import { expect, test } from "vitest";
import { citiesNamed, findCities } from "./cities";
import { citiesOfStates } from "./cities-list";
import { findStates, isState, stateOf, states } from "./states";

const names = (typed: string, state?: string, most?: number) => findCities(typed, state, most).map((city) => `${city.name}-${city.state}`);

test("every state has its cities, and no other", () => {
  expect(Object.keys(citiesOfStates).sort()).toEqual(states.map(({ code }) => code).sort());
  expect(findCities("", "DF")).toEqual([{ name: "Brasília", state: "DF" }]);
  expect(Object.values(citiesOfStates).flatMap((list) => list.split("|")).length).toBeGreaterThan(5_500);
});

test.each([
  ["goiania", "Goiânia-GO"],
  ["  GOIÂNIA ", "Goiânia-GO"],
  ["ji parana", "Ji-Paraná-RO"],
  ["jiparaná", "Ji-Paraná-RO"],
  ["olho dagua das flores", "Olho d'Água das Flores-AL"],
  ["olho d’agua das flores", "Olho d'Água das Flores-AL"],
  ["sao  joao del rei", "São João del Rei-MG"],
  ["pau dalho", "Paudalho-PE"],
  ["joao do pau dalho", "São João do Pau d'Alho-SP"],
])("%j finds %s", (typed, found) => expect(names(typed)[0]).toBe(found));

test("the same name comes first, then who starts so, then who has it", () => {
  const found = names("santa maria", "RS");
  expect(found[0]).toBe("Santa Maria-RS");
  expect(found[1]).toBe("Santa Maria do Herval-RS");
  expect(names("goiania", "GO")).toEqual(["Goiânia-GO", "Aparecida de Goiânia-GO", "Aragoiânia-GO"]);
});

test("the capital comes before the others that start so", () => {
  for (const { code, capital } of states) expect(citiesNamed(capital, code), code).toEqual([{ name: capital, state: code }]);
  expect(names("goian", "GO").slice(0, 2)).toEqual(["Goiânia-GO", "Goianápolis-GO"]);
  expect(names("goian")[0]).toBe("Goiânia-GO");
  expect(names("são").slice(0, 2)).toEqual(["São Luís-MA", "São Paulo-SP"]);
});

test("a name of many states comes once for each, or only of the one chosen", () => {
  expect(names("Bom Jesus").slice(0, 5).map((name) => name.slice(-2)).sort()).toEqual(["PB", "PI", "RN", "RS", "SC"]);
  expect(names("bom jesus", "PI")[0]).toBe("Bom Jesus-PI");
  expect(citiesNamed("bom jesus")).toHaveLength(5);
  expect(citiesNamed("goiania", "SP")).toEqual([]);
});

test("nothing typed shows the first of the state, and nothing without one", () => {
  expect(names("", "GO", 2)).toEqual(["Goiânia-GO", "Abadia de Goiás-GO"]);
  expect(names("")).toEqual([]);
  expect(names(" - ")).toEqual([]);
  expect(findCities("a", "MG")).toHaveLength(20);
  expect(names("Cidade Inventada")).toEqual([]);
});

test("a state is found by its code or its name", () => {
  for (const typed of ["GO", "go", "goias", " Goiás "]) expect(stateOf(typed)).toBe("GO");
  for (const typed of ["", "goi", "XX", "rio"]) expect(stateOf(typed)).toBeUndefined();
  const codes = (typed: string) => findStates(typed).map(({ code }) => code);
  expect(codes("go")).toEqual(["GO"]);
  expect(codes("para")).toEqual(["PA", "PB", "PR"]);
  expect(codes("ma")[0]).toBe("MA");
  expect(codes("sul")).toEqual(["MS", "RS"]);
  expect(codes("x")).toEqual([]);
  expect(codes("")).toHaveLength(27);
  expect([isState("GO"), isState("go"), isState("")]).toEqual([true, false, false]);
});
