import { openChannel } from "@/lib/open-channel";

export const memberIsGone = "member-is-gone";

// Every tab, this one included, forgets who was a member and reads the customers again: ErasureWatch does it, in the feature
// of customers, which the one that removes a member does not import.
export function tellMemberIsGone() {
  const channel = openChannel("customer-erasure");
  // Without the channel only this tab can be told. With it, this tab hears it there.
  if (!channel) return void window.dispatchEvent(new Event(memberIsGone));
  channel.postMessage({ id: "", reason: "departed" });
  channel.close();
}
