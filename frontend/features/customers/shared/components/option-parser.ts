import { createParser } from "nuqs";

const slug = (label: string) =>
  label
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replaceAll(" ", "-");

export function parseAsOption<Option extends string>(labels: Record<Option, string>) {
  const options = Object.keys(labels) as Option[];
  return createParser({
    parse: (value) => options.find((option) => slug(labels[option]) === value) ?? null,
    serialize: (option: Option) => slug(labels[option]),
  });
}
