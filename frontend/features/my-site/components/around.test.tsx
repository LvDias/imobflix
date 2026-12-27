import { QueryClientProvider } from "@tanstack/react-query";
import { screen, waitFor } from "@testing-library/react";
import { expect, it } from "vitest";
import { flat } from "@/features/properties/shared/test-support";
import { server } from "@/test/server";
import { CheckAgainNotice } from "./check-again-notice";
import { OffSiteBlock } from "./off-site-block";
import { SiteSection } from "./site-section";
import { listing, readySite, renderPanel, serveSite } from "./test-support";

const isOut = listing({ is_shown: false, holds: ["no_photo"] });
const property = { ...flat, id: isOut.property_id, code: isOut.code };

function countRequests() {
  const asked: string[] = [];
  server.events.on("request:start", ({ request }) => void asked.push(request.url));
  return asked;
}

it("on Início, tells what left the site only with it on", async () => {
  const withHold = { ...readySite.listings, with_hold: 1 };
  serveSite({ site: { state: "on", listings: withHold }, chosen: [isOut, listing({ property_id: "0193e0a0-0000-7000-8000-0000000000f9" })] });
  const { unmount } = renderPanel(<OffSiteBlock />);
  expect(await screen.findByText(/Imóveis que saíram do site/)).toBeInTheDocument();
  expect(screen.getAllByRole("listitem")).toHaveLength(1);
  expect(screen.getByRole("link", { name: "Ver em Meu site" })).toHaveAttribute("href", "/meu-site#imoveis-no-site");
  unmount();

  serveSite({ site: { state: "off", listings: withHold }, chosen: [isOut] });
  const { client } = renderPanel(<OffSiteBlock />);
  await waitFor(() => expect(client.getQueryState(["my-site", "settings"])?.status).toBe("success"));
  expect(screen.queryByText(/Imóveis que saíram do site/)).not.toBeInTheDocument();
});

it.each<[string, { permissions?: string[]; site_enabled?: boolean }]>([
  ["who only reads", { permissions: ["property:read"] }],
  ["an account without the site", { site_enabled: false }],
])("asks nothing and shows nothing to %s", async (_who, user) => {
  const asked = countRequests();
  const { container } = renderPanel(
    <>
      <OffSiteBlock />
      <SiteSection id="site" title="Site" property={property} />
      {!user.permissions && <CheckAgainNotice property={{ ...property, site: { is_checked: false, can_check: true, checkers: [] } }} />}
    </>,
    user,
  );
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(container.textContent).toBe("");
  expect(asked).toEqual([]);
  server.events.removeAllListeners();
});

it("the record of the property says how it is on the site", async () => {
  serveSite({ chosen: [isOut] });
  renderPanel(<SiteSection id="site" title="Site" property={property} />);
  expect(await screen.findAllByText("Fora: sem foto")).not.toHaveLength(0);
  expect(screen.getByRole("link", { name: "Abrir em Meu site" })).toHaveAttribute("href", "/meu-site#imoveis-no-site");
});

it("the record says that one never chosen is out, and does not take another one that the search found", async () => {
  serveSite({ chosen: [listing({ property_id: "0193e0a0-0000-7000-8000-0000000000f9", code: "IM-00421" })] });
  renderPanel(<SiteSection id="site" title="Site" property={property} />);
  expect(await screen.findByText("Este imóvel não foi escolhido para o seu site.")).toBeInTheDocument();
});

it("after the district changes, leads whoever may check, and names them to the others", () => {
  const site = { is_checked: false, can_check: true, checkers: ["Ana Exemplo"] };
  const { client, rerender } = renderPanel(<CheckAgainNotice property={{ ...property, site }} />);
  const show = (changes: Partial<typeof site>) =>
    rerender(
      <QueryClientProvider client={client}>
        <CheckAgainNotice property={{ ...property, site: { ...site, ...changes } }} />
      </QueryClientProvider>,
    );
  expect(screen.getByRole("link", { name: "Conferir textos e fotos" })).toHaveAttribute("href", `/meu-site?conferir=${property.id}`);
  show({ can_check: false, checkers: ["Ana Exemplo", "Bia Exemplo"] });
  expect(screen.queryByRole("link")).not.toBeInTheDocument();
  expect(screen.getByText("Quem pode conferir: Ana Exemplo ou Bia Exemplo.")).toBeInTheDocument();
  show({ is_checked: true });
  expect(screen.queryByRole("note")).not.toBeInTheDocument();
});
