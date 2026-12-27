import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];
export type Broker = Schemas["PublicProfileDto"] & {
  // Not there while the check of the CRECI by our team does not reach this person.
  check_state?: Schemas["CreciCheckDto"]["state"];
};
