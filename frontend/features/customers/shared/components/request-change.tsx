import type { OwnershipRequest } from "../api/use-ownership-requests";
import { MemberName } from "./member-name";

export function RequestChange({ request }: { request: Pick<OwnershipRequest, "to" | "broker_id"> }) {
  if (request.to === "broker") return <>Da imobiliária para <MemberName id={request.broker_id} /></>;
  return <>De <MemberName id={request.broker_id} /> para a imobiliária</>;
}
