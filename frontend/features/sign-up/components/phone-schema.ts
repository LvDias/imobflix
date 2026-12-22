import { z } from "zod";

export const phoneSchema = z.string().regex(/^\(\d{2}\) 9\d{4}-\d{4}$/, "Informe um celular do Brasil com DDD.");
