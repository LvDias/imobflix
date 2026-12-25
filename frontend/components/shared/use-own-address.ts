import { usePathname } from "next/navigation";
import { useState } from "react";

// Next keeps the page left behind, and there it reads the address of the page that came after. What the page read in its
// own stays until the person is back: without it, the page would open another book, or close the sheet, while hidden.
export function useOwnAddress<Address>(address: Address): Address {
  const pathname = usePathname();
  const [own] = useState(pathname);
  const [last, setLast] = useState(address);
  if (pathname !== own) return last;
  if (JSON.stringify(last) !== JSON.stringify(address)) setLast(address);
  return address;
}
