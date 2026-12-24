import type { Metadata } from "next";
import { Plan } from "./plan";

export const metadata: Metadata = { title: "Plano e uso" };

export default function Page() {
  return <Plan />;
}
