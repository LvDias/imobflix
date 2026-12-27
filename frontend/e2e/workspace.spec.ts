import type { Locator, Page, Route } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expectNothingLost, largeText } from "./large-text";
import { expect, owner, test } from "./test";

type Schemas = components["schemas"];

const refuse = (route: Route, status: number, field: string | null = null, message = "Erro") =>
  route.fulfill({ status, json: { error: { code: "error", field, message } } });

async function view(page: Page, width: number, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
}

const heading = (page: Page, name: string, level = 1) => page.getByRole("heading", { level, name });

async function mockEntry(page: Page, start: { user: Schemas["CurrentUserDto"] | null; invitation?: boolean; signingUp?: boolean }) {
  const api = { user: start.user, tokens: [] as string[], opened: start.invitation ?? false };
  const invitation = (): Schemas["OpenedInvitationDto"] => ({
    id: "0197a000-0000-7000-8000-000000000001",
    kind: "member",
    workspace_name: `Corretora ${"Exemplo".repeat(8)}`,
    workspace_kind: "individual",
    role: "assistant",
    viewer: !api.user ? "signed_out" : api.user.email === owner.email ? "recipient" : "other_email",
  });
  const join = (role: string) => {
    if (api.user) api.user = { ...api.user, workspace: { id: "conta", role, permissions: ["member:read"] } };
  };
  await page.route("**/api/me", (route) =>
    api.user ? route.fulfill({ json: { data: api.user } }) : refuse(route, 401),
  );
  await page.route("**/api/sessions/refresh", (route) => refuse(route, 401));
  await page.route("**/api/sign-ups/current", (route) =>
    start.signingUp ? route.fulfill({ json: { data: { completed: false } } }) : refuse(route, 401),
  );
  await page.route("**/api/sign-in", (route) => {
    api.user = { ...owner, workspace: null, workspaces: [] };
    return route.fulfill({ json: { data: { status: "signed_in" } } });
  });
  await page.route("**/api/opened-invitation", (route) => {
    const method = route.request().method();
    if (method === "DELETE") {
      api.opened = false;
      return route.fulfill({ status: 204 });
    }
    if (method === "POST") {
      const { token } = route.request().postDataJSON();
      api.tokens.push(token);
      if (token !== "valido") return refuse(route, 404);
      api.opened = true;
    }
    return api.opened ? route.fulfill({ json: { data: invitation() } }) : refuse(route, 404);
  });
  await page.route("**/api/opened-invitation/accept", (route) => {
    join("assistant");
    return route.fulfill({ json: { data: { id: "conta", name: "Corretora Exemplo", role: "assistant" } } });
  });
  await page.route("**/api/workspaces", (route) => {
    if (route.request().postDataJSON().document === "111.444.777-35") {
      return refuse(route, 422, "document", "Não foi possível usar este documento. Fale com o suporte.");
    }
    join("owner");
    return route.fulfill({ status: 201, json: { data: { id: "conta", name: "Ana Exemplo" } } });
  });
  return api;
}

const person = (index: number, changes: Partial<Schemas["MemberDto"]> = {}): Schemas["MemberDto"] => ({
  id: `0193e0a0-0000-7000-8000-${String(index).padStart(12, "0")}`,
  name: `Pessoa Exemplo ${index}`,
  email: `${"endereco.muito.longo.".repeat(3)}${index}@exemplo.com`,
  role: "broker",
  finance_granted: false,
  is_current_user: false,
  ...changes,
});

async function mockPeople(page: Page) {
  const api = {
    members: [person(0, { name: owner.name, email: owner.email, role: "owner", is_current_user: true }), person(1), person(2)],
    invitations: [
      { id: "i1", email: "davi@exemplo.com", kind: "member", role: "assistant", expires_at: "2026-12-28T15:00:00Z", is_expired: false },
      { id: "i2", email: person(9).email ?? "", kind: "member", role: "finance", expires_at: "2026-12-01T15:00:00Z", is_expired: true },
    ] satisfies Schemas["InvitationDto"][] as Schemas["InvitationDto"][],
    total: 0,
  };
  await page.route("**/api/members?**", (route) =>
    route.fulfill({ json: { data: api.members, meta: { page: 1, per_page: 20, total: api.total || api.members.length } } }),
  );
  await page.route("**/api/members/*", (route) => {
    const id = route.request().url().split("/").at(-1);
    const member = api.members.find((candidate) => candidate.id === id);
    if (route.request().method() === "DELETE") api.members = api.members.filter((candidate) => candidate.id !== id);
    return route.fulfill({ json: { data: member } });
  });
  await page.route("**/api/invitations?**", (route) =>
    route.fulfill({ json: { data: api.invitations, meta: { page: 1, per_page: 20, total: api.invitations.length } } }),
  );
  await page.route("**/api/invitations/*", (route) => {
    const id = route.request().url().split("/").at(-1);
    api.invitations = api.invitations.filter((invitation) => invitation.id !== id);
    return route.fulfill({ json: { data: {} } });
  });
  return api;
}

const shoot = (page: Page, name: string) =>
  process.env.SHOTS ? page.screenshot({ path: `${process.env.SHOTS}/${name}.png` }) : undefined;

const visibleButton = (page: Page, name: string) => page.getByRole("button", { name }).filter({ visible: true });

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`workspace creation has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await mockEntry(page, { user: { ...owner, workspace: null, workspaces: [] } });
      await view(page, width, colorScheme);
      await page.goto("/criar-conta");
      await expect(page.getByLabel("Nome da conta")).toHaveValue(owner.name);
      await expect(page.getByText(/^Recebeu um convite\? Antes de criar a conta/)).toBeInViewport({ ratio: 1 });
      await expectAccessible(page, width);
      await page.getByRole("button", { name: "Criar conta" }).click();
      await expect(page.getByText("CPF inválido. Confira os números.")).toBeVisible();
      await expect(page.getByLabel("CPF", { exact: true })).toBeFocused();
      await expectAccessible(page, width);
      await page.keyboard.type("11144477735");
      await page.keyboard.press("Enter");
      await expect(page.getByText(/^Não foi possível usar este documento\./)).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`choosing the kind of account has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await mockEntry(page, {
        user: { ...owner, workspace: null, workspaces: [], agency_creation_enabled: true },
      });
      await view(page, width, colorScheme);
      await page.goto("/criar-conta");
      await page.getByRole("button", { name: "Criar conta" }).click();
      await expect(page.getByText("Escolha o tipo da conta.")).toBeVisible();
      await expectAccessible(page, width);
      await shoot(page, `tipo-${width}-${colorScheme}`);
      await page.getByRole("radio", { name: /^Corretor individual/ }).click();
      await expect(page.getByLabel("CPF", { exact: true })).toBeVisible();
      await expectAccessible(page, width);
      await page.getByRole("radio", { name: /^Imobiliária/ }).click();
      await expect(page.getByLabel("CNPJ", { exact: true })).toBeVisible();
      await expect(page.getByRole("radio", { name: /^Imobiliária/ })).toBeFocused();
      await expectAccessible(page, width);
      await shoot(page, `imobiliaria-${width}-${colorScheme}`);
    });

    test(`the team of an agency has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await mockPeople(page);
      const workspaces = [{ ...owner.workspaces![0], name: "Imobiliária Exemplo", kind: "agency" }];
      await page.route("**/api/me", (route) => route.fulfill({ json: { data: { ...owner, workspaces } } }));
      await view(page, width, colorScheme);
      await page.goto("/configuracoes/membros");
      await page.getByRole("button", { name: "Convidar pessoa" }).click();
      await expect(page.getByRole("dialog").getByRole("radio")).toHaveCount(2);
      await expectAccessible(page, width);
      await shoot(page, `convidar-${width}-${colorScheme}`);
      await page.keyboard.press("Escape");
      await visibleButton(page, "Gerenciar Pessoa Exemplo 1").click();
      await expect(page.getByText("Ainda não é possível remover pessoas de uma imobiliária.")).toBeVisible();
      await expectAccessible(page, width);
      await shoot(page, `gerenciar-${width}-${colorScheme}`);
    });

    test(`invitation states have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      const api = await mockEntry(page, { user: null, invitation: true, signingUp: true });
      await view(page, width, colorScheme);
      await page.goto("/convite");
      await expect(page.getByRole("link", { name: "Fazer cadastro" })).toBeVisible();
      await expect(page.getByRole("link", { name: "Continuar de onde parei" })).toBeVisible();
      await expectAccessible(page, width);
      api.user = { ...owner, workspace: null, workspaces: [] };
      await page.reload();
      await expect(page.getByRole("button", { name: "Aceitar convite" })).toBeVisible();
      await expectAccessible(page, width);
      api.user = { ...owner, email: "bia@exemplo.com", workspace: null, workspaces: [] };
      await page.reload();
      await expect(page.getByRole("button", { name: "Sair" })).toBeVisible();
      await expectAccessible(page, width);
      api.opened = false;
      await page.reload();
      await expect(heading(page, "Este convite não vale mais")).toBeVisible();
      await expectAccessible(page, width);
      api.user = null;
      await page.reload();
      await expect(page.getByRole("link", { name: "Entrar", exact: true })).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`members, sheets and dialogs have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      const api = await mockPeople(page);
      api.total = 45;
      await view(page, width, colorScheme);
      await page.goto("/configuracoes/membros");
      await expect(page.getByText("Página 1 de 3 · 45 registros")).toBeVisible();
      await expect(page.getByText("Expira em 28/12/2026").filter({ visible: true })).toBeVisible();
      await expectAccessible(page, width);

      await page.getByRole("button", { name: "Convidar pessoa" }).click();
      const invite = page.getByRole("dialog", { name: "Convidar pessoa" });
      await invite.getByRole("button", { name: "Enviar convite" }).click();
      await expect(invite.getByText("Escolha um papel.")).toBeVisible();
      await expectAccessible(page, width);
      const box = await invite.boundingBox();
      expect((box?.x ?? 0) + (box?.width ?? 0)).toBe(width);
      expect((box?.y ?? 0) + (box?.height ?? 0)).toBe(800);
      expect(box?.width).toBe(width === 360 ? 360 : 480);
      await page.keyboard.press("Escape");
      await expect(page.getByRole("button", { name: "Convidar pessoa" })).toBeFocused();

      await visibleButton(page, "Gerenciar Pessoa Exemplo 1").click();
      await expect(page.getByRole("checkbox", { name: "Pode ver o financeiro" })).toBeVisible();
      await expectAccessible(page, width);
      await page.getByRole("button", { name: "Remover da conta" }).click();
      await expect(page.getByRole("button", { name: "Cancelar" })).toBeFocused();
      await expectAccessible(page, width);
    });

    test(`members alone, loading and error states have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      const api = await mockPeople(page);
      api.members.length = 1;
      api.invitations = [];
      await view(page, width, colorScheme);
      await page.goto("/configuracoes/membros");
      await expect(page.getByText("Só você por aqui")).toBeVisible();
      await expectAccessible(page, width);
      await page.route("**/api/members?**", () => {});
      await page.reload();
      await expect(page.getByText("Carregando pessoas…")).toBeAttached();
      await expectAccessible(page, width);
      await page.route("**/api/members?**", (route) => refuse(route, 422));
      await page.reload();
      await expect(page.getByRole("button", { name: "Tentar novamente" })).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}

for (const width of [320, 360, 1280]) {
  test(`with the sign-up closed the invitation says why an own account is not offered, at ${width}px`, async ({ page }) => {
    await mockPeople(page);
    const user = { ...owner, own_account_invitations_closed: true };
    await page.route("**/api/me", (route) => route.fulfill({ json: { data: user } }));
    await view(page, width);
    await page.goto("/configuracoes/membros");
    await page.getByRole("button", { name: "Convidar pessoa" }).click();
    const invite = page.getByRole("dialog", { name: "Convidar pessoa" });
    await expect(invite.getByText(/^“Criar a própria conta” não aparece porque o cadastro está fechado/)).toBeVisible();
    await expect(invite.getByRole("radio")).toHaveCount(4);
    await expectAccessible(page, width);
    await shoot(page, `convidar-fechado-${width}`);
  });
}

test("creating the workspace leads to the profile with one notice, by keyboard alone", async ({ page }) => {
  await mockEntry(page, { user: { ...owner, workspace: null, workspaces: [] } });
  await view(page, 360);
  await page.goto("/criar-conta");
  await expect(page.getByLabel("Nome da conta")).toBeEnabled();
  await page.getByLabel("Nome da conta").focus();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("radio", { name: "Pessoa física (CPF)" })).toBeFocused();
  await page.keyboard.press("ArrowDown", { delay: 100 });
  await expect(page.getByRole("radio", { name: "Pessoa jurídica (CNPJ)" })).toBeChecked();
  await page.keyboard.press("Tab");
  await expect(page.getByLabel("CNPJ", { exact: true })).toBeFocused();
  await page.keyboard.type("12abc34501de35");
  await expect(page.getByLabel("CNPJ", { exact: true })).toHaveValue("12.ABC.345/01DE-35");
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Criar conta" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL("/");
  await expect(page.getByText("Conta criada.")).toBeVisible();
  expect(await page.evaluate(() => sessionStorage.length)).toBe(0);
  await page.reload();
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await expect(page.getByText("Conta criada.")).toHaveCount(0);
});

test("trying again after a lost answer leads into the workspace created", async ({ page }) => {
  const api = await mockEntry(page, { user: { ...owner, workspace: null, workspaces: [] } });
  await page.route("**/api/workspaces", (route) => {
    api.user = owner;
    return route.abort();
  });
  await page.goto("/criar-conta");
  await page.getByLabel("CPF", { exact: true }).fill("52998224725");
  await page.getByRole("button", { name: "Criar conta" }).click();
  await expect(page.getByText(/^Não deu para confirmar se a conta foi criada\./)).toBeVisible();
  await page.getByRole("button", { name: "Criar conta" }).click();
  await expect(page).toHaveURL("/");
  await expect(heading(page, "Início")).toBeVisible();
});

test("the invitation link survives signing in, leaves no token behind and is accepted by click", async ({ page }) => {
  const api = await mockEntry(page, { user: null });
  await view(page, 360);
  await page.goto("/convite#token=valido");
  await expect(page.getByRole("link", { name: "Entrar", exact: true })).toBeVisible();
  await expect(page).toHaveURL("/convite");
  expect(api.tokens).toEqual(["valido"]);
  expect(await page.evaluate(() => JSON.stringify([{ ...localStorage }, { ...sessionStorage }, history.state]))).not.toContain("valido");

  await page.getByRole("link", { name: "Entrar", exact: true }).click();
  await expect(page).toHaveURL("/entrar?voltar=%2Fconvite");
  await page.getByLabel("E-mail").fill(owner.email);
  await page.getByLabel("Senha", { exact: true }).fill("senhalonga1!");
  await page.keyboard.press("Enter");
  const accept = page.getByRole("button", { name: "Aceitar convite" });
  await expect(accept).toBeVisible();
  expect(api.user?.workspace).toBeNull();
  expect((await accept.boundingBox())?.height).toBe(44);
  await accept.click();
  await expect(page).toHaveURL("/");
  await expect(page.getByText("Agora você participa da conta Corretora Exemplo.")).toBeVisible();
});

for (const size of ["360", "1280", "large"] as const) {
  test(`who is invited only to create an account never joins another, at ${size === "large" ? "320 px with large text" : `${size}px`}`, async ({ page }) => {
    const api = await mockEntry(page, { user: null });
    await page.route("**/api/opened-invitation", (route) => {
      if (route.request().method() === "DELETE") return route.fallback();
      if (route.request().method() === "POST") api.opened = true;
      const data = { id: "0197a000-0000-7000-8000-000000000002", kind: "own_account", viewer: api.user ? "recipient" : "signed_out" };
      return api.opened ? route.fulfill({ json: { data } }) : refuse(route, 404);
    });
    if (size === "large") await largeText(page);
    else await view(page, Number(size));
    const check = () => (size === "large" ? expectNothingLost(page) : expectAccessible(page, Number(size)));
    await page.goto("/convite#token=valido");
    await expect(heading(page, "Convite para criar a sua conta")).toBeVisible();
    await expect(page.getByRole("link", { name: "Fazer cadastro" })).toBeVisible();
    await check();
    // As at the end of the sign-up: signed in, with no account.
    api.user = { ...owner, workspace: null, workspaces: [] };
    await page.goto("/convite");
    await expect(page.getByRole("button", { name: "Criar minha conta" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Aceitar convite" })).toHaveCount(0);
    await check();
    await page.goto("/");
    await expect(page).toHaveURL("/criar-conta?convite=conta");
    expect(api.opened).toBe(false);
    await expect(page.getByLabel("CPF", { exact: true })).toBeEnabled();
    await expect(page.getByText(/^Recebeu um convite/)).toHaveCount(0);
    await page.getByLabel("CPF", { exact: true }).fill("52998224725");
    await page.getByRole("button", { name: "Criar conta" }).click();
    await expect(page).toHaveURL("/");
    await expect(heading(page, "Início")).toBeVisible();
  });
}

test("the token leaves the address even while the session check hangs, and is still sent after it", async ({ page }) => {
  const api = await mockEntry(page, { user: null });
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  await page.route("**/api/me", async (route) => {
    await held;
    await refuse(route, 401);
  });
  await page.goto("/convite#token=valido");
  await expect(page).toHaveURL("/convite");
  expect(api.tokens).toEqual([]);
  release();
  await expect(page.getByRole("link", { name: "Fazer cadastro" })).toBeVisible();
  await expect(page).toHaveURL("/convite");
  expect(api.tokens).toEqual(["valido"]);
});

test("joining works when the browser refuses session storage", async ({ page }) => {
  await mockEntry(page, { user: { ...owner, workspace: null, workspaces: [] }, invitation: true });
  await page.addInitScript(() => {
    Object.defineProperty(window, "sessionStorage", {
      get: () => {
        throw new DOMException("Denied", "SecurityError");
      },
    });
  });
  await page.goto("/convite");
  await page.getByRole("button", { name: "Aceitar convite" }).click();
  await expect(page).toHaveURL("/");
  await expect(heading(page, "Início")).toBeVisible();
});

test("a second link pasted in the same tab replaces the first, and Agora não goes to the workspace creation", async ({
  page,
}) => {
  const api = await mockEntry(page, { user: { ...owner, workspace: null, workspaces: [] } });
  await page.goto("/convite#token=vencido");
  await expect(heading(page, "Este convite não vale mais")).toBeVisible();
  await expect(page.getByRole("button", { name: "Ir para o Início" })).toBeVisible();
  await page.evaluate(() => (window.location.hash = "token=valido"));
  await page.getByRole("button", { name: "Agora não" }).click();
  await expect(page).toHaveURL("/criar-conta");
  expect(api.tokens).toEqual(["vencido", "valido"]);
});

test("focus goes to a list heading after a removal and after a cancelled invitation", async ({ page }) => {
  await mockPeople(page);
  await page.goto("/configuracoes/membros");
  await visibleButton(page, "Gerenciar Pessoa Exemplo 1").click();
  await page.getByRole("button", { name: "Remover da conta" }).click();
  await page.getByRole("button", { name: "Remover membro" }).click();
  await expect(page.getByText("Pessoa Exemplo 1 não faz mais parte da conta.")).toBeVisible();
  await expect(heading(page, "Pessoas na conta", 2)).toBeFocused();
  await expect(page.getByRole("dialog")).toHaveCount(0);

  for (const [email, title] of [
    ["davi@exemplo.com", "Convites pendentes"],
    [person(9).email, "Pessoas na conta"],
  ]) {
    await visibleButton(page, `Cancelar convite para ${email}`).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Cancelar convite" }).click();
    await expect(page.getByRole("alertdialog")).toHaveCount(0);
    await expect(heading(page, title ?? "", 2)).toBeFocused();
  }
  await expect(heading(page, "Convites pendentes", 2)).toHaveCount(0);
});

test("buttons and radio rows are 44px tall at 360px", async ({ page }) => {
  await mockPeople(page);
  await view(page, 360);
  await page.goto("/configuracoes/membros");
  const topOf = async (element: Locator) => {
    const box = (await element.boundingBox())!;
    return box.y + box.height / 2;
  };
  const names = ["Gerenciar Pessoa Exemplo 1", "Reenviar convite para davi@exemplo.com", "Cancelar convite para davi@exemplo.com"];
  for (const name of names) expect(await visibleButton(page, name).boundingBox()).toMatchObject({ height: 44 });
  // Beside what they are about, and not one line more for each.
  const [manage, resend, cancel] = names.map((name) => visibleButton(page, name));
  const email = page.getByText(person(1).email!, { exact: true }).filter({ visible: true });
  expect(Math.abs((await topOf(manage!)) - (await topOf(email)))).toBeLessThan(2);
  expect(await topOf(resend!)).toBe(await topOf(cancel!));
  await page.getByRole("button", { name: "Convidar pessoa" }).click();
  const rows = page.getByRole("dialog").locator("label", { hasText: "Assistente" });
  await expect(rows).not.toHaveCount(0);
  for (const row of await rows.all()) {
    expect((await row.boundingBox())?.height).toBeGreaterThanOrEqual(44);
  }
});

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`an invitation that may have gone after being discarded is said on the screen at ${width}px ${colorScheme}`, async ({ page }) => {
      await mockPeople(page);
      let release = () => {};
      const held = new Promise<void>((resolve) => (release = resolve));
      await page.route("**/api/invitations", async (route) => {
        await held;
        await refuse(route, 500);
      });
      await view(page, width, colorScheme);
      await page.goto("/configuracoes/membros");
      await page.getByRole("button", { name: "Convidar pessoa" }).click();
      await page.getByLabel("E-mail").fill("davi@exemplo.com");
      await page.getByRole("radio", { name: /^Assistente/ }).click();
      await page.getByRole("button", { name: "Enviar convite" }).click();
      await page.keyboard.press("Escape");
      await page.getByRole("button", { name: "Descartar" }).click();
      await expect(page.getByRole("dialog")).toHaveCount(0);
      release();
      await expect(page.getByText("O envio de “Convidar pessoa” pode ter sido salvo. Confira nos convites pendentes antes de repetir.")).toBeVisible();
      await expectAccessible(page, width);
      if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/falha-${width}-${colorScheme}.png` });
    });
  }
}

for (const status of [500, 201]) {
  test(`an invitation answered ${status} with the page left behind: ${status === 201 ? "the sheet is closed" : "the doubt is there"} on the way back`, async ({ page }) => {
    await mockPeople(page);
    const answer = Promise.withResolvers<void>();
    let sent = 0;
    await page.route("**/api/invitations", async (route) => {
      sent += 1;
      await answer.promise;
      if (status === 500) return refuse(route, 500);
      return route.fulfill({ status, json: { data: { id: "i3" } } });
    });
    await view(page, 1280);
    await page.goto("/configuracoes/membros");
    await page.getByRole("button", { name: "Convidar pessoa" }).click();
    await page.getByLabel("E-mail").fill("bia@exemplo.com");
    await page.getByRole("radio", { name: /^Assistente/ }).click();
    await page.getByRole("button", { name: "Enviar convite" }).click();
    await expect.poll(() => sent).toBe(1);
    await page.evaluate(() => {
      (window as unknown as { next: { router: { push: (url: string) => void } } }).next.router.push("/configuracoes/perfil");
    });
    await expect(page).toHaveURL(/\/configuracoes\/perfil$/);
    answer.resolve();
    await expect(
      page.getByText(status === 500 ? "O envio de “Convidar pessoa” pode ter sido salvo. Confira nos convites pendentes antes de repetir." : "Convite enviado para bia@exemplo.com."),
    ).toHaveCount(1);
    await page.goBack();
    await expect(page).toHaveURL(/membros$/);
    const sheet = page.getByRole("dialog").filter({ visible: true });
    if (status === 201) await expect(sheet).toHaveCount(0);
    else {
      await expect(sheet.getByLabel("E-mail")).toHaveValue("bia@exemplo.com");
      await expect(sheet.locator("[data-slot=save-failure]")).toBeFocused();
      await expect(sheet.locator("[data-slot=save-failure]")).toContainText("Não deu para confirmar se o convite foi enviado.");
    }
    expect(sent).toBe(1);
  });
}

const focusedNotice = (page: Page) => page.locator(":focus").filter({ has: page.getByRole("alert") });

async function watchFocus(page: Page) {
  const texts = await page.evaluateHandle(() => {
    const texts: string[] = [];
    document.addEventListener("focusin", ({ target }) => texts.push((target as HTMLElement).textContent ?? ""));
    return texts;
  });
  return { clear: () => texts.evaluate((texts) => void (texts.length = 0)), read: () => texts.jsonValue() };
}

test("a refusal to create the account comes into view with the focus, in one step, at 360px", async ({ page }) => {
  await mockEntry(page, { user: { ...owner, workspace: null, workspaces: [] } });
  await page.route("**/api/workspaces", (route) => refuse(route, 500));
  await page.setViewportSize({ width: 360, height: 640 });
  await page.goto("/criar-conta");
  await page.getByLabel("CPF", { exact: true }).fill("52998224725");
  const focus = await watchFocus(page);
  const submit = page.getByRole("button", { name: "Criar conta" });
  for (const turn of [1, 2]) {
    await submit.focus();
    await focus.clear();
    await page.keyboard.press("Enter");
    const notice = focusedNotice(page);
    await expect(notice, `refusal ${turn}`).toContainText("Não deu para confirmar se a conta foi criada.");
    await expect(notice).toBeInViewport({ ratio: 1 });
    expect(await focus.read()).toEqual([await notice.textContent()]);
  }
});

test("the doubt after an error of the server when a person is changed or removed comes into view with the focus at 360px", async ({ page }) => {
  await mockPeople(page);
  await page.route("**/api/members/*", (route) => refuse(route, 500));
  await page.setViewportSize({ width: 360, height: 640 });
  await page.goto("/configuracoes/membros");
  await visibleButton(page, "Gerenciar Pessoa Exemplo 1").click();
  const sheet = page.getByRole("dialog", { name: "Pessoa Exemplo 1" });
  await sheet.getByRole("radio", { name: /^Assistente/ }).click();
  const focus = await watchFocus(page);
  await sheet.getByRole("button", { name: "Salvar" }).focus();
  await focus.clear();
  await page.keyboard.press("Enter");
  const notice = focusedNotice(page);
  await expect(notice).toContainText("Não deu para confirmar se a mudança foi feita.");
  await expect(notice).toBeInViewport({ ratio: 1 });
  expect(await focus.read()).toEqual([await notice.textContent()]);

  await sheet.getByRole("button", { name: "Remover da conta" }).click();
  await page.getByRole("button", { name: "Remover membro" }).click();
  await expect(page.getByRole("alertdialog")).toHaveCount(0);
  await expect(notice).toContainText("Não deu para confirmar se a mudança foi feita.");
  await expect(notice).toBeInViewport({ ratio: 1 });
});

const inviteDoubt = "Não deu para confirmar se o convite foi enviado.";
for (const [name, answer, said] of [
  ["a refusal to invite a person", (route: Route) => refuse(route, 403), "Você não tem permissão para fazer isso."],
  [
    "the doubt after an error of the server",
    (route: Route) => refuse(route, 500),
    `${inviteDoubt} Toque de novo em Enviar convite: se ele já existir, a tela avisa.`,
  ],
  [
    "the doubt without an answer",
    (route: Route) => route.abort(),
    `${inviteDoubt} Verifique sua conexão e toque de novo em Enviar convite: se ele já existir, a tela avisa.`,
  ],
] as const) {
  test(`${name} comes into view with the focus at 360px`, async ({ page }) => {
    await mockPeople(page);
    await page.route("**/api/invitations", answer);
    await page.setViewportSize({ width: 360, height: 640 });
    await page.goto("/configuracoes/membros");
    await page.getByRole("button", { name: "Convidar pessoa" }).click();
    const sheet = page.getByRole("dialog", { name: "Convidar pessoa" });
    await sheet.getByLabel("E-mail").fill("caio@exemplo.com");
    await sheet.getByRole("radio", { name: /^Assistente/ }).click();
    await sheet.getByRole("button", { name: "Enviar convite" }).click();
    const notice = focusedNotice(page);
    await expect(notice).toHaveText(said);
    await expect(notice).toBeInViewport({ ratio: 1 });
  });
}
