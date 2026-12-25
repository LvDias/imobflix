import { expect, test } from "@playwright/test";

const description = "Clientes, negócios e finanças do corretor de imóveis em um só lugar.";

// As the robot of a chat reads it: only the HTML, with no script and no session.
for (const path of ["/", "/entrar", "/cadastro", "/convite", "/termos", "/clientes/0193e0a0-0000-7000-8000-0000000000b1", "/nao-existe"]) {
  test(`${path} tells a chat what the site is, and nothing of the page`, async ({ playwright, baseURL }) => {
    const robot = await playwright.request.newContext({ baseURL, userAgent: "WhatsApp/2.23.20.0" });
    const answer = await robot.get(path);
    expect(answer.headers()["x-robots-tag"]).toBe("noindex");
    const head = (await answer.text()).split("</head>")[0];
    const meta = (key: string) =>
      [...head.matchAll(new RegExp(`<meta (?:name|property)="${key}" content="([^"]*)"`, "g"))].map((found) => found[1]);
    expect(meta("description")).toEqual([description]);
    expect(meta("og:title")).toEqual(["Imobflix"]);
    expect(meta("og:description")).toEqual([description]);
    expect(meta("og:image")).toHaveLength(1);

    const { pathname, search } = new URL(meta("og:image")[0]);
    const image = await robot.get(pathname + search);
    expect([image.status(), image.headers()["content-type"]]).toEqual([200, "image/png"]);
    expect((await image.body()).length).toBeLessThan(300_000);
    await robot.dispose();
  });
}

test("the icons of the tab and of the home screen are ours", async ({ request }) => {
  const head = (await (await request.get("/entrar")).text()).split("</head>")[0];
  for (const rel of ["icon", "apple-touch-icon", "manifest"]) expect(head).toContain(`<link rel="${rel}"`);
  const { name, icons } = await (await request.get("/manifest.webmanifest")).json();
  expect(name).toBe("Imobflix");
  for (const src of [...icons.map((icon: { src: string }) => icon.src), "/apple-icon.png", "/favicon.ico"]) {
    expect((await request.get(src)).status(), src).toBe(200);
  }
});
