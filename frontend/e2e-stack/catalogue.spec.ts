import { randomUUID } from "node:crypto";
import type { Page } from "@playwright/test";
import { expectAccessible } from "../e2e/axe";
import { openAll } from "../e2e/record-rows";
import { fillProfile, registerAuthorized } from "./broker";
import { photosOf } from "./files";
import { passDays, withCatalogue } from "./stack";
import { button, call, expect, get, heading, newPhone, region, send, shownAccount, signUpOwner, test, type Schemas } from "./test";

type Card = Schemas["CatalogueOfferCardDto"];
type Sent = Schemas["SentAddressRequestDto"];

const title = "Casa inventada com quintal";
const notInCatalogue = "Este imóvel não está no catálogo.";
const cards = "/catalogue/offers?state=GO&city=Goi%C3%A2nia";

const day = (after = 0) => new Date(Date.now() + after * 86_400_000).toLocaleDateString("pt-BR", { timeZone: "America/Sao_Paulo" });
const dialog = (page: Page, name: string) => page.getByRole("dialog", { name, exact: true });
const asked = (page: Page) => region(page, "Endereço completo");

/** The screen as it is, on a phone and on a computer. */
async function expectWhole(page: Page) {
  const usual = page.viewportSize()!;
  for (const width of [360, 1280]) {
    await page.setViewportSize({ width, height: 800 });
    await expectAccessible(page, width);
  }
  await page.setViewportSize(usual);
}

async function enter(page: Page) {
  await page.goto("/imoveis");
  await page.getByRole("navigation", { name: "Partes de Imóveis" }).getByRole("link", { name: "Catálogo" }).click();
  await expect(heading(page, "Entre no catálogo", 2)).toBeVisible();
  await expectWhole(page);
  await page.getByLabel("WhatsApp para parceiros").fill(newPhone());
  await page.getByRole("checkbox", { name: "Li e aceito as regras do catálogo." }).check();
  await button(page, "Entrar no catálogo").click();
  await expect(heading(page, "Catálogo", 2)).toBeFocused();
}

async function ask(page: Page, opener: "Pedir endereço" | "Pedir de novo") {
  await asked(page).getByRole("button", { name: opener }).click();
  const form = dialog(page, "Pedir endereço");
  await form.getByRole("radio", { name: "Quero marcar uma visita" }).click();
  await expectWhole(page);
  await form.getByRole("button", { name: "Enviar pedido" }).click();
  await expect(asked(page)).toContainText(`Pedido enviado em ${day()}. Vale até ${day(7)}.`);
}

async function release(page: Page, days: 7 | 15, address: string) {
  await page.goto("/imoveis/catalogo/pedidos");
  await button(page, "Liberar endereço do IM-0001 para Bruno Exemplo").click();
  const sheet = dialog(page, "Liberar endereço");
  const next = () => sheet.getByRole("button", { name: "Continuar" }).click();
  await expect(sheet).toContainText(address);
  await next();
  await sheet.getByRole("radio", { name: `${days} dias` }).click();
  await next();
  await sheet.getByRole("checkbox", { name: "O proprietário concordou em mostrar o endereço a este corretor." }).check();
  await expectWhole(page);
  await sheet.getByRole("button", { name: "Liberar", exact: true }).click();
  await expect(sheet).toBeHidden();
  await expect(page.getByText(`Liberado até ${day(days)}`)).toBeVisible();
}

test("a property is offered, found and asked for, and its address opens only while it may", async ({ context: ana, newContext }) => {
  test.setTimeout(600_000);
  const [bruno, caio] = [await newContext(), await newContext()];
  const [photo] = await photosOf(ana, "teal");
  const crecis: Record<string, string> = {};
  const people = [];
  for (const [by, name, creci] of [[ana, "Ana", "10001"], [bruno, "Bruno", "10002"], [caio, "Caio", "10003"]] as const) {
    const person = await signUpOwner(by, name);
    await fillProfile(by, person.cpf, photo.buffer, { name, creci });
    const account = (await shownAccount(by))["X-Workspace-Id"];
    crecis[account] = `GO-${creci}`;
    people.push({ ...person, account });
  }
  const [{ cpf, email, phone }, { account: ofBruno }] = people;
  const property = await registerAuthorized(ana, photo.buffer);

  await withCatalogue(crecis, async (turnOff) => {
    const [ofAna, seen, other] = [await ana.newPage(), await bruno.newPage(), await caio.newPage()];
    await seen.setViewportSize({ width: 360, height: 800 });
    for (const page of [ofAna, seen, other]) await page.emulateMedia({ reducedMotion: "reduce" });
    // All that the API answers to the browser of Bruno. Read on the way: a page that is left takes its answers with it.
    const answers: { path: string; body: string }[] = [];
    await bruno.route("**/api/**", async (route) => {
      const response = await route.fetch();
      answers.push({ path: new URL(route.request().url()).pathname, body: await response.text() });
      await route.fulfill({ response });
    });
    const mine = ofAna.getByRole("list", { name: "Meus no catálogo" });
    const act = async (name: string) => {
      await ofAna.goto("/imoveis/catalogo/meus");
      await button(ofAna, "Mais ações de IM-0001").click();
      await button(ofAna, `${name} IM-0001`).click();
    };
    const lastSent = async () => (await get<Sent[]>(bruno, "/catalogue/requests/sent"))[0];
    const openAddress = async () => (await call(bruno, "POST", `/catalogue/requests/${(await lastSent()).id}/address`)).status;

    await test.step("the three enter with a WhatsApp and the rules", async () => {
      expect((await call(caio, "GET", cards)).status).toBe(404);
      await enter(ofAna);
      await enter(seen);
      await send(caio, "PUT", "/catalogue/participation", {
        version: 0, partner_whatsapp: `+55${newPhone()}`, accepted_rules_version: 1,
      } satisfies Schemas["SaveCatalogueParticipationBody"]);
    });

    await test.step("Ana offers a property to everybody", async () => {
      await ofAna.getByRole("link", { name: "Meus no catálogo" }).click();
      await button(ofAna, "Pôr um imóvel").click();
      await button(ofAna, "Escolher IM-0001").click();
      const sheet = dialog(ofAna, "Conferir textos e fotos");
      const next = () => sheet.getByRole("button", { name: "Continuar" }).click();
      await sheet.getByLabel("Título", { exact: true }).fill(title);
      await sheet.getByLabel("Descrição", { exact: true }).fill("Sol da manhã e quintal.");
      await expect(sheet.getByText("Tipo", { exact: true })).toBeVisible();
      await sheet.getByRole("checkbox", { name: /^Conferi os textos e as fotos/ }).check();
      await expectWhole(ofAna);
      await next();
      await expect(sheet.getByRole("checkbox", { name: "No catálogo" })).toBeChecked();
      await next();
      await expect(sheet.getByRole("radio", { name: "Todos os corretores do catálogo" })).toBeChecked();
      await next();
      await sheet.getByRole("checkbox", { name: /^A autorização assinada permite/ }).check();
      await next();
      const shown = sheet.getByRole("group", { name: "Como os outros vão ver" });
      await expect(shown).toContainText(title);
      await expect(shown).not.toContainText("Rua Escondida");
      await expectWhole(ofAna);
      await sheet.getByRole("button", { name: "Pôr no catálogo" }).click();
      await expect(ofAna.getByText("Imóvel no catálogo.")).toBeVisible();
      await expect(mine).toContainText("Todos os corretores");
      await expectWhole(ofAna);
    });

    const card = seen.getByRole("link", { name: new RegExp(`^R\\$\\s450\\.000\\s+${title}\\s+Setor Inventado, Goiânia`) });
    const [offer] = await get<Card[]>(caio, cards);
    const cover = offer.cover.images.at(-1)!.url;

    await test.step("Bruno finds it by the filters, with its photo and without its address", async () => {
      await seen.goto("/imoveis/catalogo");
      const filter = async (upTo: string) => {
        await button(seen, /^Filtros/).click();
        const form = dialog(seen, "Filtros");
        await form.getByLabel("Bairro").selectOption("Setor Inventado");
        await form.getByLabel("até", { exact: true }).fill(upTo);
        await form.getByRole("button", { name: "Ver resultados" }).click();
      };
      await expect(card).toBeVisible();
      await filter("440000");
      await expect(seen.getByText("Nada encontrado com estes filtros")).toBeVisible();
      await expect(card).toHaveCount(0);
      await filter("500000");
      await expect(card).toBeVisible();
      const width = () => card.locator("img").evaluate((image: HTMLImageElement) => image.naturalWidth);
      await expect.poll(width).toBeGreaterThan(0);
      expect(await width()).toBeLessThanOrEqual(1024);
      await expectWhole(seen);

      await card.click();
      await expect(heading(seen, title)).toBeVisible();
      await expect(seen).toHaveURL(new RegExp(`/imoveis/catalogo/${offer.id}$`));
      await expect(asked(seen)).toContainText("Você vê só o bairro.");
      await expectWhole(seen);
      const read = JSON.stringify((await call(bruno, "GET", `/catalogue/offers/${offer.id}`)).body) + (await seen.content());
      for (const kept of ["Rua Escondida", "Nota Reservada", "Olga Reservada", "Rua Reservada", cpf, email, phone, property.id]) {
        expect(read.includes(kept), kept).toBe(false);
      }
    });

    await test.step("a photo is only for who sees the property, and nothing on the way keeps it", async () => {
      const response = await bruno.request.get(cover);
      expect(response.status()).toBe(200);
      expect(response.headers()).toMatchObject({
        "content-type": "image/webp",
        "cache-control": "no-store",
        "x-content-type-options": "nosniff",
        "content-security-policy": "default-src 'none'; frame-ancestors 'none'",
      });
      expect((await caio.request.get(cover)).status()).toBe(200);
      expect((await (await newContext()).request.get(cover)).status()).toBe(401);
    });

    await test.step("only for Bruno, Caio sees nothing, as if it had never been there", async () => {
      await act("Quem vê");
      const sheet = dialog(ofAna, "Quem vê no catálogo");
      await sheet.getByRole("radio", { name: "Só quem eu escolher" }).click();
      await sheet.getByLabel("Estado (UF)").selectOption("GO");
      await sheet.getByLabel("Número do CRECI").fill("10002");
      await sheet.getByRole("button", { name: "Adicionar" }).click();
      await expect(sheet.getByRole("list", { name: "Quem vê" })).toContainText("Bruno Exemplo");
      await expectWhole(ofAna);
      await sheet.getByRole("button", { name: "Salvar" }).click();
      await expect(ofAna.getByText("Quem vê foi salvo.")).toBeVisible();
      await expect(mine).toContainText("1 corretor");

      const never = randomUUID();
      const body = { reason: "visit", action_id: randomUUID() };
      for (const [method, path, data] of [["GET", "", undefined], ["POST", "/requests", body]] as const) {
        const closed = await call(caio, method, `/catalogue/offers/${offer.id}${path}`, data);
        expect(closed.status).toBe(404);
        expect(closed).toEqual(await call(caio, method, `/catalogue/offers/${never}${path}`, data));
      }
      expect((await caio.request.get(cover)).status()).toBe(404);
      for (const [by, status] of [[ana, 200], [bruno, 404], [caio, 404]] as const) {
        expect((await call(by, "GET", `/catalogue/desk/${property.id}`)).status).toBe(status);
      }
      expect(await get(caio, cards)).toEqual([]);
      for (const city of ["", "?state=GO&city=Goi%C3%A2nia"]) {
        expect(await get(caio, `/catalogue/places${city}`)).toEqual({ cities: [], first_city: null, categories: [], districts: [] });
      }
      await other.goto("/imoveis/catalogo");
      await expect(other.getByText("O catálogo ainda está vazio")).toBeVisible();
      await expectWhole(other);
      await other.goto(`/imoveis/catalogo/${offer.id}`);
      await expect(other.getByText(notInCatalogue)).toBeVisible();
      await expectWhole(other);
    });

    await test.step("Bruno asks for the address, and Ana sees it in Início", async () => {
      await seen.reload();
      await ask(seen, "Pedir endereço");
      await ofAna.goto("/");
      const line = region(ofAna, "Catálogo").getByRole("link", { name: "Bruno Exemplo pediu o endereço do imóvel IM-0001." });
      await expect(line).toBeVisible();
      await expectWhole(ofAna);
      await line.click();
      const request = ofAna.getByRole("listitem", { name: /^IM-0001/ });
      await expect(request).toBeFocused();
      await expect(request).toContainText("Quer marcar uma visita");
      await expectWhole(ofAna);
    });

    await test.step("released for 7 days, the address is on the screen only on the button", async () => {
      await release(ofAna, 7, "Rua Escondida, 77");
      await seen.reload();
      await expect(asked(seen)).toContainText(`Endereço liberado para você até ${day(7)}.`);
      expect(await seen.content()).not.toContain("Rua Escondida");
      await bruno.unrouteAll({ behavior: "wait" });
      for (const path of ["/places", "/offers", `/offers/${offer.id}`, `/offers/${offer.id}/requests`]) {
        expect(answers.map((answer) => answer.path)).toContain(`/api/catalogue${path}`);
      }
      const told = answers.filter(({ body }) => body.includes("Rua Escondida") || body.includes('"77"'));
      expect(told.map(({ path }) => path)).toEqual([]);
      await button(seen, "Ver endereço").click();
      await expect(asked(seen)).toContainText("Rua Escondida, 77");
      await expectWhole(seen);
      await seen.reload();
      await expect(button(seen, "Ver endereço")).toBeVisible();
      expect(await seen.content()).not.toContain("Rua Escondida");
      await ofAna.reload();
      await expect(ofAna.getByText(`Abriu o endereço em ${day()}`)).toBeVisible();
    });

    await test.step("another street closes the address at once", async () => {
      await ofAna.goto(`/imoveis/${property.id}`);
      await openAll(ofAna);
      await button(ofAna, "Editar Localização").click();
      const location = dialog(ofAna, "Editar Localização");
      await location.getByLabel("Rua").fill("Rua Trocada");
      await location.getByRole("button", { name: "Salvar" }).click();
      await expect(location).toBeHidden();

      await button(seen, "Ver endereço").click();
      await expect(asked(seen)).toContainText(`Seu acesso ao endereço terminou em ${day()}.`);
      for (const street of ["Rua Escondida", "Rua Trocada"]) expect(await seen.content()).not.toContain(street);
      expect(await openAddress()).toBe(404);
      await ofAna.goto("/imoveis/catalogo/pedidos");
      await expect(ofAna.getByText(`Acesso encerrado em ${day()}: o endereço do imóvel mudou`)).toBeVisible();
    });

    await test.step("a new request, refused, says from when to ask again and never why", async () => {
      await ask(seen, "Pedir de novo");
      await ofAna.reload();
      await button(ofAna, "Não liberar o endereço do IM-0001 para Bruno Exemplo").click();
      const question = ofAna.getByRole("alertdialog", { name: "Não liberar o endereço?" });
      await question.getByRole("button", { name: "Não liberar" }).click();
      await expect(ofAna.getByText("Endereço não liberado.")).toBeVisible();
      await seen.reload();
      await expect(asked(seen)).toContainText(`Não liberado em ${day()}. Você pode pedir de novo a partir de ${day(7)}.`);
      await expect(asked(seen).getByRole("button")).toHaveCount(0);
      const early = await call(bruno, "POST", `/catalogue/offers/${offer.id}/requests`, { reason: "visit", action_id: randomUUID() });
      expect(early.status).toBe(409);
    });

    await test.step("released for 15 days, it opens on the last one, and not on the 16th", async () => {
      passDays(ofBruno, 7);
      await seen.reload();
      await ask(seen, "Pedir de novo");
      await release(ofAna, 15, "Rua Trocada, 77");
      passDays(ofBruno, 15);
      await seen.reload();
      await expect(asked(seen)).toContainText(`Endereço liberado para você até ${day()}.`);
      await button(seen, "Ver endereço").click();
      await expect(asked(seen)).toContainText("Rua Trocada, 77");

      passDays(ofBruno, 1);
      expect(await openAddress()).toBe(404);
      await seen.reload();
      await expect(asked(seen)).toContainText(`Seu acesso ao endereço terminou em ${day(-1)}.`);
      await expect(button(seen, "Ver endereço")).toHaveCount(0);
      await ofAna.goto("/imoveis/catalogo/pedidos");
      await expect(ofAna.getByText(`Acesso encerrado em ${day(-1)}`, { exact: true })).toBeVisible();
    });

    await test.step("out of the catalogue, it is gone for Bruno, with the request that waited", async () => {
      await ask(seen, "Pedir de novo");
      await act("Tirar do catálogo");
      const question = ofAna.getByRole("alertdialog", { name: "Tirar este imóvel do catálogo?" });
      await question.getByRole("button", { name: "Tirar do catálogo" }).click();
      await expect(ofAna.getByText("Nenhum imóvel seu no catálogo")).toBeVisible();
      await seen.reload();
      await expect(seen.getByText(notInCatalogue)).toBeVisible();
      expect((await bruno.request.get(cover)).status()).toBe(404);
      await expect.poll(async () => (await lastSent()).status, { timeout: 60_000 }).toBe("cancelled");
      await seen.goto("/imoveis/catalogo/pedidos?ver=enviados");
      await expect(seen.getByText(`Seu pedido foi cancelado em ${day()}.`)).toBeVisible();
      await expectWhole(seen);
      await ofAna.goto("/imoveis/catalogo/pedidos");
      await expect(ofAna.getByText(`Cancelado em ${day()}: o imóvel saiu do catálogo`)).toBeVisible();
      await expectWhole(ofAna);
    });

    await test.step("with the switch off every route and link is gone", async () => {
      const { id } = await lastSent();
      const reads = [
        "/participation", "/notices", "/places", "/offers?state=GO&city=Goi%C3%A2nia", `/offers/${offer.id}`, "/desk", `/desk/${property.id}`,
        "/requests/sent", "/requests/received",
      ];
      const writes = [
        ["PUT", "/participation"], ["POST", "/brokers/search"], ["PUT", `/desk/${property.id}`], ["DELETE", `/desk/${property.id}?version=1`],
        ["POST", "/desk/confirm"], ["POST", `/desk/${property.id}/confirm`], ["POST", `/offers/${offer.id}/requests`],
        ...["withdraw", "release", "refuse", "end", "address"].map((what) => ["POST", `/requests/${id}/${what}`]),
      ];
      // It answers until then, so a 404 later is of the switch.
      for (const path of ["/participation", "/notices", "/places", "/desk", "/requests/sent", "/requests/received"]) {
        expect((await call(ana, "GET", `/catalogue${path}`)).status, path).toBe(200);
      }
      turnOff();
      for (const by of [ana, bruno]) {
        expect((await get<Schemas["CurrentUserDto"]>(by, "/me")).catalogue_enabled).toBeUndefined();
        for (const path of reads) expect((await call(by, "GET", `/catalogue${path}`)).status, path).toBe(404);
        for (const [method, path] of writes) expect((await call(by, method, `/catalogue${path}`, {})).status, `${method} ${path}`).toBe(404);
        expect((await by.request.get(cover)).status()).toBe(404);
      }
      for (const path of ["", "/meus", "/pedidos", `/${offer.id}`]) {
        await ofAna.goto(`/imoveis/catalogo${path}`);
        await expect(heading(ofAna, "Página não encontrada")).toBeVisible();
      }
      for (const [path, name] of [["/", "Início"], ["/imoveis", "Imóveis"], [`/imoveis/${property.id}`, "Casa, Setor Inventado"]]) {
        await ofAna.goto(path);
        await expect(heading(ofAna, name)).toBeVisible();
        await expect(ofAna.getByRole("link", { name: /catálogo/i })).toHaveCount(0);
        await expect(ofAna.getByRole("heading", { name: "Catálogo" })).toHaveCount(0);
      }
    });
  });
});
