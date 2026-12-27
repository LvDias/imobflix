import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { inDoubt } from "@/components/shared/in-doubt";
import { Toaster } from "@/components/ui/sonner";
import { templates } from "@/e2e/site-templates-looks";
import { server } from "@/test/server";
import { readPreviewAddress } from "../preview/address";
import { PreviewShell } from "../preview/preview-shell";
import { doubt, type MySite, type OwnTemplate } from "./api";
import { partNames } from "./draft";
import { TemplateRow } from "./template-row";
import { TemplatesPage } from "./templates-page";
import { noticeTexts } from "./words";

const place = vi.hoisted(() => ({ pathname: "", push: vi.fn() }));
vi.mock("next/navigation", () => ({ usePathname: () => place.pathname, useRouter: () => ({ push: place.push }) }));
vi.mock("@/lib/api/send", async (original) => ({ ...(await original<object>()), confirmPerson: vi.fn() }));

const siteUrl = "*/api/site";
const lookUrl = "*/api/site/look";
const undoUrl = "*/api/site/look/undo";

const mine: MySite = {
  version: 4,
  state: "off",
  missing: [],
  address: "ana-exemplo",
  address_changes_left: 5,
  accent: "green",
  headline: null,
  whatsapp: null,
  look: templates[0].look,
  look_name: "Vitrine",
  own_template_state: null,
  is_look_unreadable: false,
  has_previous_look: false,
  look_notices: [],
  has_active_form: true,
  listings: { chosen: 0, shown: 0, shown_for_sale: 0, shown_for_rent: 0, with_hold: 0, waiting_check: 0 },
  is_indexed: false,
  off_reason: null,
  next_address_change_on: null,
  portrait: null,
};
const changed: MySite = { ...mine, version: 5, look: templates[1].look, look_name: "Apresentação", has_previous_look: true };

const answer = (site: MySite) => HttpResponse.json({ data: site });
const refuse = (status: number, code: string) => HttpResponse.json({ error: { code, message: "x" } }, { status });

const id = "0193e0a0-0000-7000-8000-0000000000c1";
const other = "0193e0a0-0000-7000-8000-0000000000c2";
const own: OwnTemplate = {
  id,
  version: 2,
  name: "Casas de campo",
  accent: "blue",
  look: { ...templates[1].look, from: { ready: null, template_id: id } },
};
const saveUrl = `*/api/site/templates/${id}`;

function serve(site: MySite, mineToo: OwnTemplate[] = []) {
  server.use(
    http.get(siteUrl, () => answer(site)),
    http.get("*/api/site/templates", () => HttpResponse.json({ data: { ready: templates, own: mineToo, unreadable: [] } })),
  );
}

function open(page: React.ReactNode, pathname = "/meu-site/previa/apresentacao", search = "") {
  place.pathname = pathname;
  return render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <NuqsTestingAdapter hasMemory searchParams={search}>
        {page}
      </NuqsTestingAdapter>
      <Toaster />
    </QueryClientProvider>,
  );
}

const unreadable = /Não deu para ler o modelo salvo no seu site, e por isso ele aparece com o modelo Vitrine\./;
const use = () => screen.findByRole("button", { name: "Usar no meu site" });

beforeEach(() => {
  place.push.mockReset();
  serve(mine);
});

describe("the address of the preview", () => {
  it.each([
    ["/meu-site/previa", undefined, "/meu-site/previa", ""],
    ["/meu-site/previa/imoveis/casa-im-0042", undefined, "/meu-site/previa", "/imoveis/casa-im-0042"],
    ["/meu-site/previa/busca-primeiro", { ready: "direct" }, "/meu-site/previa/busca-primeiro", ""],
    ["/meu-site/previa/bairros/contato", { ready: "districts" }, "/meu-site/previa/bairros", "/contato"],
    [`/meu-site/previa/modelo-${id}/sobre`, { template_id: id }, `/meu-site/previa/modelo-${id}`, "/sobre"],
    // A link of a draft, opened in another tab.
    ["/meu-site/previa/rascunho", undefined, "/meu-site/previa/rascunho", ""],
    ["/meu-site/previa/rascunho/imoveis/casa-im-0042", undefined, "/meu-site/previa/rascunho", "/imoveis/casa-im-0042"],
    ["/meu-site/previa/modelo-1", undefined, "/meu-site/previa", "/modelo-1"],
    ["/meu-site/previa/outro", undefined, "/meu-site/previa", "/outro"],
  ])("reads %s", (pathname, choice, base, path) => {
    expect(readPreviewAddress(pathname)).toEqual({ choice, base, path });
  });
});

describe("the choice", () => {
  it("says which one the site has, and links each one to its preview", async () => {
    open(<TemplatesPage />);
    const links = await screen.findAllByRole("link");
    expect(links.map((link) => link.getAttribute("href"))).toEqual(
      ["vitrine", "apresentacao", "busca-primeiro", "bairros"].map((word) => `/meu-site/previa/${word}`),
    );
    expect(links.filter((link) => link.hasAttribute("aria-current"))).toEqual([links[0]]);
    expect(links[0]).toHaveTextContent("No seu site");
  });

  it("says that the saved one could not be read, before another one is chosen", async () => {
    const { unmount } = open(<TemplatesPage />);
    expect(await screen.findAllByRole("link")).toHaveLength(4);
    expect(screen.queryByText(unreadable)).not.toBeInTheDocument();
    unmount();

    serve({ ...mine, is_look_unreadable: true });
    open(<TemplatesPage />);
    expect(await screen.findByText(unreadable)).toBeInTheDocument();
  });

  it("reads again what failed", async () => {
    server.use(http.get("*/api/site/templates", () => refuse(500, "internal")));
    open(<TemplatesPage />);
    expect(await screen.findByText("Não foi possível carregar os modelos.")).toBeInTheDocument();
    serve(mine);
    await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
    expect(await screen.findAllByRole("link")).toHaveLength(4);
  });
});

describe("the links inside the preview", () => {
  it("leaves an e-mail to the browser", async () => {
    let wasTaken: boolean | undefined;
    window.addEventListener(
      "click",
      (event) => {
        wasTaken = event.defaultPrevented;
        event.preventDefault();
      },
      { once: true },
    );
    open(<PreviewShell><a href="mailto:suporte@exemplo.com">Avisar</a></PreviewShell>);
    await userEvent.click(screen.getByRole("link", { name: "Avisar" }));
    expect(wasTaken).toBe(false);
    expect(place.push).not.toHaveBeenCalled();
  });

  it("opens a page of the site by the router", async () => {
    // A plain link on purpose: the preview has to take the click from links that are not a Link.
    // eslint-disable-next-line @next/next/no-html-link-for-pages
    open(<PreviewShell><a href="/meu-site/previa/bairros/imoveis">Ver a primeira página</a></PreviewShell>);
    await userEvent.click(screen.getByRole("link", { name: "Ver a primeira página" }));
    expect(place.push).toHaveBeenCalledExactlyOnceWith("/meu-site/previa/bairros/imoveis");
  });

  it("goes to the content of the site, and not to the one of the page behind it", async () => {
    Element.prototype.scrollIntoView = vi.fn();
    open(
      <>
        <main id="conteudo" tabIndex={-1}>Atrás</main>
        <PreviewShell>
          <a href="#conteudo">Pular para o conteúdo</a>
          <main id="conteudo" tabIndex={-1}>Site</main>
        </PreviewShell>
      </>,
    );
    await userEvent.click(screen.getByRole("link", { name: "Pular para o conteúdo" }));
    expect(screen.getByText("Site")).toHaveFocus();
    expect(place.push).not.toHaveBeenCalled();
  });
});

describe("the own templates", () => {
  const page = (search = "") => open(<TemplatesPage />, "/meu-site/modelos", search);
  const sheet = (name: string) => screen.findByRole("dialog", { name });
  // The button of a step waits a little, for a double click.
  const press = async (name: string | RegExp) => {
    const button = await screen.findByRole("button", { name });
    await waitFor(() => expect(button).toBeEnabled());
    await userEvent.click(button);
  };

  it("without one, it invites to begin", async () => {
    page();
    expect(await screen.findByText("Você ainda não criou um modelo.")).toBeInTheDocument();
    await press("Criar modelo");
    expect(await sheet("Criar modelo")).toBeInTheDocument();
  });

  it("with 20 it offers no other one, also by the address", async () => {
    serve(mine, Array.from({ length: 20 }, (_, place) => ({ ...own, id: id.slice(0, -2) + (place + 10), name: `Modelo ${place}` })));
    page("?novo=1");
    expect(await screen.findByText("Você já tem 20 modelos. Apague um para criar outro.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Criar modelo" })).not.toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    await press("Mais ações Modelo 3");
    expect(screen.getByRole("button", { name: "Editar Modelo 3" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Duplicar Modelo 3" })).not.toBeInTheDocument();
  });

  it("creates one step by step, and only then offers it to the site", async () => {
    const sent: unknown[] = [];
    server.use(
      http.post("*/api/site/templates", async ({ request }) => {
        sent.push(await request.json());
        serve(mine, [own]);
        return HttpResponse.json({ data: own }, { status: 201 });
      }),
    );
    page("?novo=1");
    await sheet("Criar modelo");
    await userEvent.click(screen.getByRole("radio", { name: "Bairros" }));
    await press("Continuar");
    expect(await screen.findByRole("heading", { name: "O que aparece?" })).toHaveFocus();
    await userEvent.click(screen.getByRole("checkbox", { name: "Destaques" }));
    await press("Continuar");
    expect(await screen.findByRole("heading", { name: "Em que ordem?" })).toHaveFocus();
    await press("Continuar");
    // Without them, there is no size to choose.
    expect(await screen.findByRole("heading", { name: "Cor e imagens" })).toHaveFocus();
    await userEvent.click(screen.getByRole("radio", { name: "Azul" }));
    await press("Continuar");
    await press("Salvar modelo");
    expect(await screen.findByText("Dê um nome ao modelo.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "  Casas de campo ");
    await press("Salvar modelo");
    expect(await screen.findByRole("heading", { name: "Modelo salvo." })).toHaveFocus();
    const { opening, home, contact_page } = templates[3].look;
    expect(sent).toEqual([
      { name: "Casas de campo", accent: "blue", look: { opening, home: home.filter(({ block }) => block !== "highlights"), contact_page } },
    ]);
    await press("Agora não");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByText("Casas de campo")).toBeInTheDocument();
  }, 20_000);

  it("moves a part, says its new place and keeps the focus", async () => {
    serve(mine, [own]);
    page(`?editar=${id}`);
    await sheet("Editar modelo");
    await press(/^Em que ordem\?/);
    const names = () => screen.getAllByRole("button", { name: /^Subir/ }).map((button) => button.textContent);
    const [first, second] = own.look.home.map(({ block }) => partNames[block]);
    expect(screen.queryByRole("button", { name: `Subir ${first}` })).not.toBeInTheDocument();
    expect(names()[0]).toBe(`Subir ${second}`);
    await press(`Descer ${first}`);
    expect(names()[0]).toBe(`Subir ${first}`);
    expect(screen.getByText(`${first}, 3 de ${own.look.home.length + 1}`)).toBeInTheDocument();
    expect(document.activeElement).toHaveTextContent(new RegExp(`${first}$`));
  });

  const rename = async (name: string) => {
    await press(/^Nome do modelo/);
    const field = screen.getByRole("textbox", { name: "Nome" });
    await userEvent.clear(field);
    await userEvent.type(field, name);
  };

  it("changed in another tab: puts only what was changed here over the newer one", async () => {
    const sent: unknown[] = [];
    const home = own.look.home.filter(({ block }) => block !== "highlights");
    const newer: OwnTemplate = { ...own, version: 7, name: "Outro", accent: "pink", look: { ...own.look, home } };
    serve(mine, [own]);
    server.use(
      http.put(saveUrl, async ({ request }) => {
        const body = (await request.json()) as { version: number; name: string };
        sent.push(body);
        if (body.version === 7) return HttpResponse.json({ data: { ...newer, version: 8, name: body.name } });
        serve(mine, [newer]);
        return refuse(409, "conflict");
      }),
    );
    page(`?editar=${id}`);
    await sheet("Editar modelo");
    await rename("Chácaras");
    await press("Salvar modelo");
    expect(await screen.findByText("O que você mudou continua aqui.")).toBeInTheDocument();
    await press("Recarregar");
    await waitFor(() => expect(screen.queryByText("O que você mudou continua aqui.")).not.toBeInTheDocument());
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Chácaras");
    await press("Salvar modelo");
    expect(await screen.findByRole("heading", { name: "Modelo salvo." })).toBeInTheDocument();
    const { opening, contact_page } = own.look;
    expect(sent).toHaveLength(2);
    expect(sent[1]).toEqual({ version: 7, name: "Chácaras", accent: "pink", look: { opening, home, contact_page } });
  });

  it("after a lost answer, a refusal does not say that somebody else changed it", async () => {
    const replies = [() => HttpResponse.error(), () => refuse(409, "conflict")];
    serve(mine, [own]);
    server.use(http.put(saveUrl, () => replies.shift()!()));
    page(`?editar=${id}`);
    await sheet("Editar modelo");
    await rename("Chácaras");
    await press("Salvar modelo");
    expect(await screen.findByText(/Não deu para confirmar se o modelo foi salvo\./)).toBeInTheDocument();
    await press("Salvar modelo");
    expect(await screen.findByRole("button", { name: "Recarregar" })).toBeInTheDocument();
    expect(screen.getByText(/Não deu para confirmar se o modelo foi salvo\./)).toBeInTheDocument();
    expect(screen.queryByText(/em outro lugar/)).not.toBeInTheDocument();
  });

  it("deleted in another tab: says so, and saves what is here as a new one", async () => {
    const created = vi.fn();
    serve(mine, [own]);
    server.use(
      http.put(saveUrl, () => {
        serve(mine);
        return refuse(404, "not_found");
      }),
      http.post("*/api/site/templates", async ({ request }) => {
        created(((await request.json()) as { name: string }).name);
        return HttpResponse.json({ data: { ...own, id: other, version: 1, name: "Chácaras" } }, { status: 201 });
      }),
    );
    page(`?editar=${id}`);
    await sheet("Editar modelo");
    await rename("Chácaras");
    await press("Salvar modelo");
    const line = await screen.findByText("Este modelo foi apagado. Se você salvar, ele vira um modelo novo.");
    await waitFor(() => expect(line).toHaveFocus());
    expect(created).not.toHaveBeenCalled();
    await press("Salvar modelo");
    expect(await screen.findByRole("heading", { name: "Modelo salvo." })).toBeInTheDocument();
    expect(created).toHaveBeenCalledExactlyOnceWith("Chácaras");
  });

  it("not readable any more: does not say that it was deleted", async () => {
    serve(mine, [own]);
    server.use(
      http.put(saveUrl, () => {
        const unreadable = [{ id, version: 7, name: own.name }];
        server.use(http.get("*/api/site/templates", () => HttpResponse.json({ data: { ready: templates, own: [], unreadable } })));
        return refuse(404, "not_found");
      }),
    );
    page(`?editar=${id}`);
    await sheet("Editar modelo");
    await rename("Chácaras");
    await press("Salvar modelo");
    const line = await screen.findByText("Não deu para ler como este modelo está agora. Se você salvar, ele vira um modelo novo.");
    await waitFor(() => expect(line).toHaveFocus());
    expect(screen.queryByText(/foi apagado/)).not.toBeInTheDocument();
  });

  it("shows a refused name in its place, and does not say that a lost answer saved nothing", async () => {
    const replies = [
      () => HttpResponse.json({ error: { code: "validation", field: "name", message: "Você já tem um modelo com este nome." } }, { status: 422 }),
      () => HttpResponse.error(),
    ];
    serve(mine, [own]);
    server.use(http.post("*/api/site/templates", () => replies.shift()!()));
    page(`?duplicar=${id}`);
    await sheet("Duplicar modelo");
    await press("Salvar modelo");
    expect(await screen.findByText("Você já tem um modelo com este nome.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Casas de campo (cópia)");
    await press("Salvar modelo");
    expect(await screen.findByText(/Não deu para confirmar se o modelo foi salvo\. Confira na lista/)).toBeInTheDocument();
  });

  it("asks for a photo when a property was chosen and no photo was", async () => {
    const save = vi.fn();
    serve(mine, [own]);
    server.use(
      http.post("*/api/site/templates", save),
      http.get("*/api/site/preview/listings", () =>
        HttpResponse.json({ data: [], purposes: [], purpose: "sale", facets: [], meta: { page: 1, per_page: 12, total: 0 } }),
      ),
    );
    page(`?duplicar=${id}`);
    await sheet("Duplicar modelo");
    await press(/^Cor e imagens/);
    const group = screen.getByRole("radiogroup", { name: "Imagem da página Contato" });
    await userEvent.click(within(group).getByRole("radio", { name: "Escolher de um imóvel" }));
    expect(await screen.findByText("Ainda não há nenhum imóvel no site.")).toBeInTheDocument();
    await press("Salvar modelo");
    expect(await screen.findByText("Escolha uma foto.")).toBeInTheDocument();
    expect(save).not.toHaveBeenCalled();
  });

  it("asks before it erases, and says that the site stays when it is in use", async () => {
    const erased = vi.fn();
    serve({ ...mine, look: own.look, look_name: own.name, own_template_state: "current" }, [own]);
    server.use(
      http.delete(saveUrl, ({ request }) => {
        erased(new URL(request.url).search);
        serve(mine);
        return new HttpResponse(null, { status: 204 });
      }),
    );
    page();
    await screen.findByText("Casas de campo");
    await press("Mais ações Casas de campo");
    await press("Apagar Casas de campo");
    const question = await screen.findByRole("alertdialog", { name: "Apagar o modelo Casas de campo?" });
    expect(question).toHaveTextContent("O seu site continua como está. Não dá para desfazer.");
    expect(erased).not.toHaveBeenCalled();
    await userEvent.click(within(question).getByRole("button", { name: "Apagar" }));
    expect(await screen.findByText("Modelo apagado.")).toBeInTheDocument();
    expect(erased).toHaveBeenCalledExactlyOnceWith("?version=2");
    await waitFor(() => expect(screen.queryByText("Casas de campo")).not.toBeInTheDocument());
  });

  it("offers only the deletion of one that cannot be read", async () => {
    const erased = vi.fn();
    const unreadable = [{ id: other, version: 3, name: "Do futuro" }];
    server.use(
      http.get("*/api/site/templates", () => HttpResponse.json({ data: { ready: templates, own: [], unreadable } })),
      http.delete(`*/api/site/templates/${other}`, ({ request }) => {
        erased(new URL(request.url).search);
        return new HttpResponse(null, { status: 204 });
      }),
    );
    page();
    expect(await screen.findByText("Do futuro")).toBeInTheDocument();
    expect(screen.getByText("Não deu para ler este modelo. Você só pode apagar.")).toBeInTheDocument();
    expect(screen.queryByText("Você ainda não criou um modelo.")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Do futuro$/ })).toHaveAccessibleName("Apagar Do futuro");
    await press("Apagar Do futuro");
    const question = await screen.findByRole("alertdialog", { name: "Apagar o modelo Do futuro?" });
    await userEvent.click(within(question).getByRole("button", { name: "Apagar" }));
    await waitFor(() => expect(erased).toHaveBeenCalledExactlyOnceWith("?version=3"));
  });

  it("says when the address is of one that was deleted", async () => {
    serve(mine, [own]);
    page(`?editar=${other}`);
    expect(await screen.findByText(/Este modelo não está na sua lista\./)).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});

describe("using a template", () => {
  it("off the air changes at once, with the version that was read", async () => {
    const sent: unknown[] = [];
    server.use(
      http.put(lookUrl, async ({ request }) => {
        sent.push(await request.json());
        serve(changed);
        return answer(changed);
      }),
    );
    open(<PreviewShell>pages</PreviewShell>);
    await userEvent.click(await use());
    expect(await screen.findByText("Modelo trocado.")).toBeInTheDocument();
    expect(sent).toEqual([{ version: 4, ready: "portrait" }]);
    await waitFor(() => expect(place.push).toHaveBeenCalledWith("/meu-site/modelos"));
  });

  it("on the air sends nothing before the answer to the question", async () => {
    const save = vi.fn(() => answer({ ...changed, state: "on" }));
    serve({ ...mine, state: "on" });
    server.use(http.put(lookUrl, save));
    open(<PreviewShell>pages</PreviewShell>);
    await userEvent.click(await use());
    const question = await screen.findByRole("alertdialog", { name: "Usar este modelo agora?" });
    expect(save).not.toHaveBeenCalled();
    await userEvent.click(within(question).getByRole("button", { name: "Usar agora" }));
    await waitFor(() => expect(save).toHaveBeenCalledOnce());
  });

  it("a second press while it saves sends nothing more", async () => {
    let finish = () => {};
    const save = vi.fn(async () => {
      await new Promise<void>((resolve) => (finish = resolve));
      return answer(changed);
    });
    server.use(http.put(lookUrl, save));
    open(<PreviewShell>pages</PreviewShell>);
    await userEvent.click(await use());
    await userEvent.click(await screen.findByRole("button", { name: "Trocando…" }));
    await waitFor(() => expect(save).toHaveBeenCalled());
    finish();
    await waitFor(() => expect(place.push).toHaveBeenCalled());
    expect(save).toHaveBeenCalledOnce();
  });

  it("changed in another tab: stays in the preview, reads again and sends the new version", async () => {
    const sent: unknown[] = [];
    server.use(
      http.put(lookUrl, async ({ request }) => {
        const body = (await request.json()) as { version: number };
        sent.push(body.version);
        return body.version === 9 ? answer({ ...changed, version: 10 }) : refuse(409, "conflict");
      }),
    );
    open(<PreviewShell>pages</PreviewShell>);
    const button = await use();
    serve({ ...mine, version: 9 });
    await userEvent.click(button);
    expect(await screen.findByText(/O modelo que você está vendo continua escolhido\./)).toBeInTheDocument();
    expect(place.push).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Recarregar" }));
    await waitFor(() => expect(screen.queryByText(/continua escolhido/)).not.toBeInTheDocument());
    expect(screen.getByRole("group", { name: "Prévia: Apresentação. Só você vê." })).toHaveFocus();
    await userEvent.click(await use());
    await waitFor(() => expect(sent).toEqual([4, 9]));
  });

  it("without an answer it does not say that nothing changed", async () => {
    server.use(http.put(lookUrl, () => HttpResponse.error()));
    open(<PreviewShell>pages</PreviewShell>);
    await userEvent.click(await use());
    expect(await screen.findByText(/Não deu para confirmar se o modelo foi trocado\. Confira antes de repetir\./)).toBeInTheDocument();
    expect(place.push).not.toHaveBeenCalled();
  });

  it("after a lost answer, a refusal does not say that somebody else changed it", async () => {
    const replies = [() => HttpResponse.error(), () => refuse(409, "conflict")];
    server.use(http.put(lookUrl, () => replies.shift()!()));
    open(<PreviewShell>pages</PreviewShell>);
    await userEvent.click(await use());
    expect(await screen.findByText(/Não deu para confirmar/)).toBeInTheDocument();
    await userEvent.click(await use());
    expect(await screen.findByRole("button", { name: "Recarregar" })).toBeInTheDocument();
    expect(screen.getByText(/Não deu para confirmar/)).toBeInTheDocument();
    expect(screen.queryByText(/alterados em outro lugar/)).not.toBeInTheDocument();
  });

  it.each([
    ["", false, /não foi salva/i],
    [", also when an earlier one was lost", true, /Não deu para confirmar/],
  ])("an answer that arrives after the preview closed is still said, and opens nothing%s", async (_name, wasLost, text) => {
    if (wasLost) inDoubt.add(doubt);
    let finish = () => {};
    server.use(
      http.put(lookUrl, async () => {
        await new Promise<void>((resolve) => (finish = resolve));
        return refuse(409, "conflict");
      }),
    );
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    place.pathname = "/meu-site/previa/apresentacao";
    const screenOf = (isOpen: boolean) => (
      <QueryClientProvider client={client}>
        {isOpen && <PreviewShell>pages</PreviewShell>}
        <Toaster />
      </QueryClientProvider>
    );
    const { rerender } = render(screenOf(true));
    await userEvent.click(await use());
    await screen.findByRole("button", { name: "Trocando…" });
    rerender(screenOf(false));
    await waitFor(() => finish());
    finish();
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(place.push).not.toHaveBeenCalled();
  });
});

describe("the row “Modelo”", () => {
  const openRow = async (site: MySite) => {
    open(<TemplateRow site={site} />);
    await userEvent.click(screen.getByRole("button", { name: /Modelo/ }));
  };

  it("says each thing that does not appear, and offers no return without a previous one", async () => {
    const kinds = Object.keys(noticeTexts) as (keyof typeof noticeTexts)[];
    await openRow({ ...mine, look_notices: kinds.map((kind) => ({ kind, code: null })) });
    for (const kind of kinds) expect(screen.getByText(noticeTexts[kind].text, { exact: false })).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Ver perfil" })).toHaveLength(2);
    expect(screen.queryByRole("button", { name: "Voltar ao anterior" })).not.toBeInTheDocument();
  });

  it("says which property took its photo away, and leads to another one", async () => {
    const site: MySite = { ...mine, look: own.look, look_name: own.name, own_template_state: "current" };
    await openRow({ ...site, look_notices: [{ kind: "contact_photo_left", code: "IM-0042" }] });
    expect(screen.getByText(/A imagem da página Contato não aparece: o imóvel IM-0042 saiu do site\./)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /^Escolher outra/ })).toHaveAttribute("href", `/meu-site/modelos?editar=${id}`);
    expect(screen.getByRole("link", { name: "Ver imóveis" })).toHaveAttribute("href", "/meu-site#imoveis-no-site");
  });

  it("offers the newer version of its own one", async () => {
    const sent: unknown[] = [];
    const site: MySite = { ...mine, look: own.look, look_name: own.name, own_template_state: "changed" };
    serve(site, [own]);
    server.use(
      http.put(lookUrl, async ({ request }) => {
        sent.push(await request.json());
        return answer({ ...site, version: 5, own_template_state: "current" });
      }),
    );
    await openRow(site);
    expect(screen.getByText(/versão anterior deste modelo\. “Atualizar o site” também põe de volta a cor do modelo\./)).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Atualizar o site" }));
    await waitFor(() => expect(sent).toEqual([{ version: 4, template_id: id }]));
  });

  it("of one that was deleted, offers to keep what the site has", async () => {
    await openRow({ ...mine, look: own.look, look_name: "Modelo próprio, já apagado da lista", own_template_state: "deleted" });
    expect(screen.getByRole("link", { name: "Salvar como modelo" })).toHaveAttribute("href", "/meu-site/modelos?novo=do-site");
  });

  it.each([
    ["changed in another tab", () => refuse(409, "conflict"), /não foi salva/i],
    ["without an answer", () => HttpResponse.error(), /Não deu para confirmar se o modelo foi trocado/],
  ])("says when going back failed: %s", async (_name, reply, text) => {
    server.use(http.post(undoUrl, reply));
    await openRow(changed);
    await userEvent.click(screen.getByRole("button", { name: "Voltar ao anterior" }));
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.queryByText("Modelo trocado.")).not.toBeInTheDocument();
  });

  it("says that the saved one could not be read, before going back writes over it", async () => {
    await openRow({ ...mine, is_look_unreadable: true, has_previous_look: true });
    expect(screen.getByText(unreadable)).toBeInTheDocument();
  });

  it("a refusal after a lost answer does not say that nothing was saved", async () => {
    inDoubt.add(doubt);
    server.use(http.post(undoUrl, () => refuse(409, "conflict")));
    await openRow(changed);
    await userEvent.click(screen.getByRole("button", { name: "Voltar ao anterior" }));
    expect(await screen.findByText(/Não deu para confirmar se o modelo foi trocado/)).toBeInTheDocument();
  });

  it("two presses go back only once, also from two places", async () => {
    let finish = () => {};
    const undo = vi.fn(async () => {
      await new Promise<void>((resolve) => (finish = resolve));
      return answer({ ...mine, version: 6, has_previous_look: true });
    });
    server.use(http.post(undoUrl, undo));
    // The second row is the place of the notice, which also has the button.
    open(<><TemplateRow site={changed} /><TemplateRow site={changed} /></>);
    for (const row of screen.getAllByRole("button", { name: /Modelo/ })) await userEvent.click(row);
    const [first, second] = screen.getAllByRole("button", { name: "Voltar ao anterior" });
    await userEvent.dblClick(first);
    await userEvent.click(second);
    await waitFor(() => expect(undo).toHaveBeenCalled());
    finish();
    expect(await screen.findByText("Modelo trocado.")).toBeInTheDocument();
    expect(undo).toHaveBeenCalledOnce();
  });
});
