import { openChannel } from "@/lib/open-channel";

// Every tab, this one included, forgets who was a member and reads the customers again: ErasureWatch does it, in the feature
// of customers, which the one that removes a member does not import.
export function tellMemberIsGone() {
  const channel = openChannel("customer-erasure");
  channel?.postMessage({ id: "", reason: "departed" });
  channel?.close();
}
