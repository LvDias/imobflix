import type { components } from "../lib/api/schema";
import stored from "./site-templates.json" with { type: "json" };

// A test of the API, `the_scenes_have_the_templates_of_the_server`, compares the file with its answer.
export const templates = stored as unknown as components["schemas"]["SiteTemplateDto"][];
