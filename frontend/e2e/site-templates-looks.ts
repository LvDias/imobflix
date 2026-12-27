import type { components } from "../lib/api/schema";

type Schemas = components["schemas"];
type Template = Schemas["SiteTemplateDto"];
type Look = Schemas["SiteReadyLookDto"];

const template = (ready: Look, name: string, look: Omit<Template["look"], "from">): Template => ({
  name,
  look: { from: { ready }, ...look },
});

export const templates: Template[] = [
  template("showcase", "Vitrine", {
    opening: { size: "large", picture: { source: "portrait" } },
    home: [{ block: "search" }, { block: "highlights", size: "first_large", up_to: 6 }, { block: "areas" }, { block: "contact" }],
    contact_page: { picture: { source: "first_highlight" } },
  }),
  template("portrait", "Apresentação", {
    opening: { size: "large", picture: { source: "portrait" } },
    home: [{ block: "about" }, { block: "highlights", size: "equal", up_to: 3 }, { block: "areas" }, { block: "contact" }],
    contact_page: { picture: { source: "portrait" } },
  }),
  template("direct", "Busca primeiro", {
    opening: { size: "small", picture: null },
    home: [{ block: "search" }, { block: "highlights", size: "equal", up_to: 6 }, { block: "contact" }],
    contact_page: { picture: null },
  }),
  template("districts", "Bairros", {
    opening: { size: "small", picture: { source: "portrait" } },
    home: [{ block: "areas" }, { block: "search" }, { block: "highlights", size: "list", up_to: 6 }, { block: "contact" }],
    contact_page: { picture: { source: "first_highlight" } },
  }),
];
