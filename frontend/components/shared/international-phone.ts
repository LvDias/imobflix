import { formatPhone } from "./phone-field";

export type Country = { region: string; code: string; name: string };

export const invalidWhatsapp = "Informe um WhatsApp válido.";

const callingCodes =
  "AF93 AL355 DZ213 AS1 AD376 AO244 AI1 AG1 AR54 AM374 AW297 AU61 AT43 AZ994 BS1 BH973 BD880 BB1 BY375 BE32 BZ501 " +
  "BJ229 BM1 BT975 BO591 BA387 BW267 VG1 BN673 BG359 BF226 BI257 KH855 CM237 CA1 CV238 KY1 CF236 TD235 CL56 " +
  "CN86 CO57 KM269 CG242 CD243 CK682 CR506 CI225 HR385 CU53 CW599 CY357 CZ420 DK45 DJ253 DM1 DO1 EC593 EG20 SV503 " +
  "GQ240 ER291 EE372 SZ268 ET251 FK500 FO298 FJ679 FI358 FR33 GF594 PF689 GA241 GM220 GE995 DE49 GH233 GI350 GR30 " +
  "GL299 GD1 GP590 GU1 GT502 GG44 GN224 GW245 GY592 HT509 HN504 HK852 HU36 IS354 IN91 ID62 IR98 IQ964 IE353 IM44 " +
  "IL972 IT39 JM1 JP81 JE44 JO962 KZ7 KE254 KI686 KW965 KG996 LA856 LV371 LB961 LS266 LR231 LY218 LI423 LT370 " +
  "LU352 MO853 MG261 MW265 MY60 MV960 ML223 MT356 MH692 MQ596 MR222 MU230 MX52 FM691 MD373 MC377 MN976 ME382 MS1 " +
  "MA212 MZ258 MM95 NA264 NR674 NP977 NL31 NC687 NZ64 NI505 NE227 NG234 KP850 MK389 MP1 NO47 OM968 PK92 PW680 " +
  "PS970 PA507 PG675 PY595 PE51 PH63 PL48 PT351 PR1 QA974 RE262 RO40 RU7 RW250 KN1 LC1 PM508 VC1 WS685 SM378 ST239 " +
  "SA966 SN221 RS381 SC248 SL232 SG65 SX1 SK421 SI386 SB677 SO252 ZA27 KR82 SS211 ES34 LK94 SD249 SR597 SE46 CH41 " +
  "SY963 TW886 TJ992 TZ255 TH66 TL670 TG228 TO676 TT1 TN216 TR90 TM993 TC1 TV688 VI1 UG256 UA380 AE971 GB44 US1 " +
  "UY598 UZ998 VU678 VE58 VN84 YE967 ZM260 ZW263 XK383";

const mainRegions = ["US", "RU", "GB"];

const regionNames = new Intl.DisplayNames("pt-BR", { type: "region" });

export const brazil: Country = { region: "BR", code: "55", name: "Brasil" };

export const countries: Country[] = [
  brazil,
  ...callingCodes
    .split(" ")
    .map((entry) => {
      const region = entry.slice(0, 2);
      return { region, code: entry.slice(2), name: regionNames.of(region) ?? region };
    })
    .sort((a, b) => a.name.localeCompare(b.name, "pt-BR")),
];

export function countryOf(digits: string) {
  const matches = countries.filter(({ code }) => digits.startsWith(code));
  return matches.find(({ region }) => mainRegions.includes(region)) ?? matches[0];
}

export function isValidInternationalPhone(phone: string) {
  if (phone.startsWith("+55")) return /^\+55[1-9]{2}(?:9\d{8}|[2-5]\d{7})$/.test(phone);
  return /^\+\d{8,15}$/.test(phone) && countryOf(phone.slice(1)) !== undefined;
}

export function formatInternationalPhone(phone: string) {
  if (phone.startsWith("+55")) return formatPhone(phone);
  const country = countryOf(phone.slice(1));
  if (!country) return phone;
  const national = phone.slice(country.code.length + 1);
  return `+${country.code} ${national.replace(/\d{3}(?=\d{2})/g, "$& ")}`;
}
