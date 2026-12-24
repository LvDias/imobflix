import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";

type Schemas = components["schemas"];
type Summary = Schemas["PropertySummaryDto"];

const permissions = [...(owner.workspace?.permissions ?? []), "property:read", "property:write", "property:manage"];
const id = (index: number) => `0193e0a0-0000-7000-8000-f${String(index).padStart(11, "0")}`;

const summary = (index: number, more: Partial<Summary> = {}): Summary => ({
  id: id(index),
  code: `IM-${String(index).padStart(4, "0")}`,
  status: "available",
  title: "Apartamento de 3 quartos com varanda e vista para o parque, Setor Bueno",
  purpose: "sale",
  category: "apartment",
  state: "GO",
  city: "Goiânia",
  district: "Setor Bueno",
  sale_price_cents: 65_000_000,
  private_area: "82",
  total_area_unit: "square_meter",
  bedrooms: 3,
  parking_spaces: 2,
  updated_at: "2026-12-20T15:00:00Z",
  ...more,
});

const rows: Summary[] = [
  summary(1),
  summary(2, {
    title: "Casa em condomínio, Residencial Inventado das Palmeiras Altas",
    category: "condominium_house",
    status: "reserved",
    purpose: "sale_and_rent",
    sale_price_cents: 99_999_999_999,
    rent_cents: 1_250_000,
    monthly_total_cents: 1_480_050,
  }),
  summary(3, { title: "Fazenda, Zona Rural", category: "farm", sale_price_cents: null, total_area: "1250.5", total_area_unit: "hectare", bedrooms: null }),
  summary(4, { status: "sold" }),
  summary(5, { status: "off_market" }),
];

async function serve(page: Page, more: { list?: Summary[]; enabled?: boolean } = {}) {
  const { list = rows, enabled = true } = more;
  const sent: unknown[] = [];
  const asked: URL[] = [];
  await page.route("**/api/me", (route) =>
    route.fulfill({
      json: { data: { ...owner, properties_enabled: enabled, workspace: { ...owner.workspace, permissions } } },
    }),
  );
  await page.route("**/api/properties**", (route) => {
    const request = route.request();
    asked.push(new URL(request.url()));
    if (request.method() === "GET") {
      return route.fulfill({ json: { data: list, meta: { page: 1, per_page: 20, total: list.length } } });
    }
    sent.push(request.postDataJSON());
    return route.fulfill({
      status: 422,
      json: { error: { code: "validation_error", field: "district", message: "Informe o bairro." } },
    });
  });
  await page.route("**/api/properties/places", (route) =>
    route.fulfill({ json: { data: [{ state: "GO", city: "Goiânia", districts: ["Centro", "Setor Bueno"] }] } }),
  );
  return { sent, asked };
}

async function open(page: Page, path: string, width: number, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
  await expect(page.locator("html")).toHaveClass(new RegExp(colorScheme));
}

const main = (page: Page) => page.getByRole("main");
const sheet = (page: Page, name: string) => page.getByRole("dialog", { name });

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test.describe(`${width}px ${colorScheme}`, () => {
      test("the list and its filters have no axe violations", async ({ page }) => {
        await serve(page);
        await open(page, "/imoveis", width, colorScheme);
        await expect(main(page).getByRole("link", { name: /^Fazenda/ })).toBeVisible();
        await expectAccessible(page, width);
        await page.getByRole("button", { name: "Filtros" }).click();
        await expect(sheet(page, "Filtros")).toBeVisible();
        await expectAccessible(page, width);
      });

      test("the empty list has no axe violations", async ({ page }) => {
        await serve(page, { list: [] });
        await open(page, "/imoveis", width, colorScheme);
        await expect(page.getByText("Nenhum imóvel ainda")).toBeVisible();
        await expectAccessible(page, width);
      });

      test("the form has no axe violations, with every field and its errors", async ({ page }) => {
        await serve(page);
        await open(page, "/imoveis?novo=1", width, colorScheme);
        const form = sheet(page, "Cadastrar imóvel");
        await expect(form).toBeVisible();
        await expectAccessible(page, width);
        await form.getByLabel("Categoria").selectOption("Cobertura");
        await form.getByRole("button", { name: "Mais dados" }).click();
        await expect(form.getByLabel("Quartos")).toBeVisible();
        await form.getByRole("button", { name: "Salvar" }).click();
        await expect(form.getByText("Escolha a finalidade.")).toBeVisible();
        await expectAccessible(page, width);
      });
    });
  }
}

test("fills the required fields with the keyboard and lands on the refused one", async ({ page }) => {
  const { sent } = await serve(page);
  await open(page, "/imoveis", 1280);
  await page.getByRole("button", { name: "Cadastrar imóvel" }).focus();
  await page.keyboard.press("Enter");
  const form = sheet(page, "Cadastrar imóvel");
  await form.getByRole("radio", { name: "Venda", exact: true }).focus();
  await page.keyboard.press("Space");
  await form.getByLabel("Categoria").selectOption("Casa");
  await form.getByLabel("Estado (UF)").selectOption("GO");
  await form.getByLabel("Cidade").fill("Goiânia");
  await form.getByLabel("Bairro").fill("Setor Bueno");
  await page.keyboard.press("Enter");
  await expect(form.getByText("Informe o bairro.")).toBeVisible();
  await expect(form.getByLabel("Bairro")).toBeFocused();
  expect(sent).toHaveLength(1);
  await form.getByRole("button", { name: "Cancelar" }).click();
  await page.getByRole("button", { name: "Descartar" }).click();
  await expect(form).toBeHidden();
  await expect(page.getByRole("button", { name: "Cadastrar imóvel" })).toBeFocused();
});

test("never puts a CPF in the address nor in a request", async ({ page }) => {
  const { asked } = await serve(page);
  await open(page, "/imoveis", 1280);
  await expect(main(page).getByRole("link", { name: /^Fazenda/ })).toBeVisible();
  const before = asked.length;
  await page.getByRole("searchbox").fill("529.982.247-25");
  await expect(page.getByText("Aqui não dá para buscar por CPF ou CNPJ.")).toBeVisible();
  await expect(page).toHaveURL(/\/imoveis$/);
  expect(asked).toHaveLength(before);
});

test("does not exist while it is off", async ({ page }) => {
  const { asked } = await serve(page, { enabled: false });
  await open(page, "/imoveis", 1280);
  await expect(page.getByRole("heading", { level: 1, name: "Página não encontrada" })).toBeVisible();
  await expect(page).toHaveTitle(/^Página não encontrada/);
  await expect(page.getByRole("navigation", { name: "Principal" }).getByRole("link", { name: "Imóveis" })).toHaveCount(0);
  expect(asked).toEqual([]);
});
