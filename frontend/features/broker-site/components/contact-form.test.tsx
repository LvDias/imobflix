import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { server } from "@/test/server";
import { ContactForm, isWhatsapp } from "./contact-form";

const leads = "*/api/public/sites/ana-exemplo/leads";
const listing = { code: "IM-0042", title: "Apartamento", isReserved: false, purposes: ["sale", "rent"] as ("sale" | "rent")[] };
const given = {
  name: "Ana Exemplo",
  form: { consent_version: 3, consent_text: "Autorizo Ana Exemplo a guardar os dados." },
  whatsapp: "https://wa.me/1?text=imovel",
  generalWhatsapp: "https://wa.me/1?text=geral",
  list: "/corretor/ana-exemplo/imoveis",
  sendTo: { address: "ana-exemplo" },
};

let bodies: Record<string, unknown>[];
const answers = (respond: () => Response) =>
  server.use(
    http.post(leads, async ({ request }) => {
      bodies.push((await request.json()) as Record<string, unknown>);
      return respond();
    }),
  );
const refused = (status: number, code: string, field?: string) => () =>
  HttpResponse.json({ error: { code, message: "Não", field } }, { status });
const send = () => userEvent.click(screen.getByRole("button", { name: "Enviar" }));
const fill = async () => {
  await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), " Bia Exemplo ");
  await userEvent.type(screen.getByRole("textbox", { name: "WhatsApp com DDD" }), "(62) 99999-0000");
  await userEvent.click(screen.getByRole("checkbox", { name: /^Autorizo Ana Exemplo/ }));
};

beforeEach(() => {
  bodies = [];
});

it.each([
  ["(62) 99999-0000", true],
  ["62 3333-0000", true],
  ["5562999990000", true],
  ["+351 912 345 678", true],
  ["99999-0000", false],
  ["+12", false],
  ["abc", false],
])("reads %s as a WhatsApp: %s", (typed, isRight) => expect(isWhatsapp(typed)).toBe(isRight));

it("sends what was filled, about the property, and says that it arrived", async () => {
  answers(() => new HttpResponse(null, { status: 202 }));
  window.history.replaceState(null, "", "/corretor/ana-exemplo/imoveis/ap-im-0042?preco-ate=100");
  render(<ContactForm {...given} listing={listing} />);
  expect(screen.getByRole("checkbox", { name: /^Autorizo/ })).not.toBeChecked();
  await fill();
  await userEvent.click(screen.getByRole("radio", { name: "Alugar" }));
  await send();
  expect(await screen.findByRole("heading", { name: "Recebemos seus dados." })).toHaveFocus();
  expect(screen.getByRole("link", { name: "Ver outros imóveis" })).toHaveAttribute("href", given.list);
  expect(bodies).toEqual([
    {
      submission_id: expect.stringMatching(/^[\da-f-]{36}$/),
      name: "Bia Exemplo",
      whatsapp: "(62) 99999-0000",
      email: null,
      message: null,
      consent: true,
      consent_version: 3,
      website: "",
      page_url: `${window.location.origin}/corretor/ana-exemplo/imoveis/ap-im-0042`,
      property_code: "IM-0042",
      property_purpose: "rent",
    },
  ]);
});

it("does not send while something is missing, and goes to the first one", async () => {
  answers(() => new HttpResponse(null, { status: 202 }));
  render(<ContactForm {...given} />);
  await send();
  expect(await screen.findByText("Informe o seu nome.")).toBeInTheDocument();
  const name = screen.getByRole("textbox", { name: "Nome" });
  expect(name).toHaveFocus();
  expect(name).toHaveAccessibleDescription("Informe o seu nome.");
  expect(screen.getByText("Informe o WhatsApp com DDD, como (62) 99999-0000.")).toBeInTheDocument();
  expect(screen.getByText("Marque a autorização para enviar.")).toBeInTheDocument();
  expect(bodies).toEqual([]);
});

it("asks to rent, without a question, about a property that is only to rent", async () => {
  answers(() => new HttpResponse(null, { status: 202 }));
  render(<ContactForm {...given} listing={{ ...listing, purposes: ["rent"] }} />);
  expect(screen.queryByRole("radio")).not.toBeInTheDocument();
  await fill();
  await send();
  await waitFor(() => expect(bodies).toMatchObject([{ property_code: "IM-0042", property_purpose: "rent" }]));
});

it("talks about something else: without the property, in the form and in the conversation", async () => {
  answers(() => new HttpResponse(null, { status: 202 }));
  render(<ContactForm {...given} listing={listing} />);
  const conversation = () => screen.getByRole("link", { name: /^Conversar no WhatsApp/ });
  expect(conversation()).toHaveAttribute("href", given.whatsapp);
  await userEvent.click(screen.getByRole("button", { name: "Falar de outro assunto" }));
  expect(screen.getByRole("textbox", { name: "Nome" })).toHaveFocus();
  expect(screen.queryByText(/IM-0042/)).not.toBeInTheDocument();
  expect(screen.queryByRole("radio")).not.toBeInTheDocument();
  expect(conversation()).toHaveAttribute("href", given.generalWhatsapp);
  await fill();
  await send();
  await waitFor(() => expect(bodies).toMatchObject([{ property_code: null, property_purpose: null }]));
});

describe("when it is not received", () => {
  it.each([
    ["Muitos envios. Tente de novo mais tarde.", refused(429, "rate_limited")],
    ["Este formulário não está mais recebendo.", refused(404, "not_found")],
    ["Não foi possível enviar agora. Tente de novo mais tarde.", refused(500, "internal")],
    ["Não foi possível confirmar o envio. Verifique sua conexão e tente de novo.", () => HttpResponse.error()],
  ])("says it, and keeps what was filled: %s", async (text, respond) => {
    answers(respond);
    render(<ContactForm {...given} />);
    await fill();
    await userEvent.type(screen.getByRole("textbox", { name: "E-mail (opcional)" }), "bia@exemplo.com.br");
    await userEvent.type(screen.getByRole("textbox", { name: "Mensagem (opcional)" }), "Tenho pressa.");
    await send();
    expect((await screen.findByRole("alert")).textContent).toBe(text);
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue(" Bia Exemplo ");
    expect(screen.getByRole("textbox", { name: "WhatsApp com DDD" })).toHaveValue("(62) 99999-0000");
    expect(screen.getByRole("textbox", { name: "E-mail (opcional)" })).toHaveValue("bia@exemplo.com.br");
    expect(screen.getByRole("textbox", { name: "Mensagem (opcional)" })).toHaveValue("Tenho pressa.");
    expect(screen.getByRole("checkbox", { name: /^Autorizo/ })).toBeChecked();
  });

  it("goes to the field that the API refused", async () => {
    answers(refused(422, "validation", "whatsapp"));
    render(<ContactForm {...given} />);
    await fill();
    await send();
    const field = screen.getByRole("textbox", { name: "WhatsApp com DDD" });
    await waitFor(() => expect(field).toHaveAccessibleDescription("Informe o WhatsApp com DDD, como (62) 99999-0000."));
    expect(field).toHaveFocus();
  });

  it("sends again as the same request, so that it counts once", async () => {
    answers(() => HttpResponse.error());
    render(<ContactForm {...given} />);
    await fill();
    await send();
    await screen.findByRole("alert");
    answers(() => new HttpResponse(null, { status: 202 }));
    await send();
    await screen.findByRole("heading", { name: "Recebemos seus dados." });
    expect(bodies).toHaveLength(2);
    expect(bodies[1].submission_id).toBe(bodies[0].submission_id);
  });

  it.each([
    ["a field", () => userEvent.type(screen.getByRole("textbox", { name: "Mensagem (opcional)" }), "Tenho pressa.")],
    ["the purpose", () => userEvent.click(screen.getByRole("radio", { name: "Alugar" }))],
    ["the subject", () => userEvent.click(screen.getByRole("button", { name: "Falar de outro assunto" }))],
  ])("sends as another request after a change of %s, so that the change is not lost", async (_, change) => {
    answers(() => HttpResponse.error());
    render(<ContactForm {...given} listing={listing} />);
    await fill();
    await send();
    await screen.findByRole("alert");
    await change();
    await send();
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1].submission_id).not.toBe(bodies[0].submission_id);
    // And this one, sent again, is still one.
    await waitFor(() => expect(screen.getByRole("alert")).toBeInTheDocument());
    await send();
    await waitFor(() => expect(bodies).toHaveLength(3));
    expect(bodies[2]).toEqual(bodies[1]);
  });

  it("takes the message off when the next try has a wrong field", async () => {
    answers(refused(500, "internal"));
    render(<ContactForm {...given} />);
    await fill();
    await send();
    await screen.findByRole("alert");
    await userEvent.clear(screen.getByRole("textbox", { name: "Nome" }));
    await send();
    expect(await screen.findByText("Informe o seu nome.")).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(bodies).toHaveLength(1);
  });

  it("does not send twice with a second press", async () => {
    let answer = () => {};
    server.use(
      http.post(leads, async ({ request }) => {
        bodies.push((await request.json()) as Record<string, unknown>);
        await new Promise<void>((resolve) => (answer = resolve));
        return new HttpResponse(null, { status: 202 });
      }),
    );
    render(<ContactForm {...given} />);
    await fill();
    await send();
    await userEvent.click(await screen.findByRole("button", { name: "Enviando…" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    answer();
    await screen.findByRole("heading", { name: "Recebemos seus dados." });
    expect(bodies).toHaveLength(1);
  });
});

it("sends nothing in the preview", async () => {
  const fetching = vi.spyOn(globalThis, "fetch");
  render(<ContactForm {...given} sendTo="preview" />);
  await fill();
  await send();
  expect(await screen.findByRole("alert")).toHaveTextContent("Prévia: nada foi enviado.");
  expect(fetching).not.toHaveBeenCalled();
  fetching.mockRestore();
});

it("without the form has only the conversation, and without both has nothing", () => {
  const { container, rerender } = render(<ContactForm {...given} form={undefined} />);
  expect(screen.getByRole("link", { name: /^Conversar no WhatsApp/ })).toBeInTheDocument();
  expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
  rerender(<ContactForm {...given} form={undefined} whatsapp={undefined} />);
  expect(container).toBeEmptyDOMElement();
});
