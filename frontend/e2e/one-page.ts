/** A PDF with one page, 200 by 300, and what is drawn on it. The other objects start at number 5. */
export function onePage(
  drawing: string,
  {
    resources = "",
    others = [],
    content = `<< /Length ${drawing.length} >>\nstream\n${drawing}\nendstream`,
  }: { resources?: string; others?: string[]; content?: string } = {},
) {
  const objects = [
    "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Contents 4 0 R /Resources << ${resources} >> >>`,
    content,
    ...others,
  ];
  let text = "%PDF-1.4\n";
  const places = objects.map((object, index) => {
    const place = text.length;
    text += `${index + 1} 0 obj\n${object}\nendobj\n`;
    return `${String(place).padStart(10, "0")} 00000 n \n`;
  });
  const start = text.length;
  const size = objects.length + 1;
  return Buffer.from(
    `${text}xref\n0 ${size}\n0000000000 65535 f \n${places.join("")}trailer\n<< /Size ${size} /Root 1 0 R >>\nstartxref\n${start}\n%%EOF`,
  );
}

// A black square as a copier writes it, in CCITT group 4, which is not decoded here.
export const scan = "q 200 0 0 300 0 0 cm BI /W 8 /H 8 /BPC 1 /CS /G /F [/AHx /CCF] /DP [null << /K -1 /Columns 8 /Rows 8 >>] ID 26A2FFFE002002> EI Q";
