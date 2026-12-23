const lastDays = (verb: string, day: number) =>
  day > 28 ? `${verb} no dia ${day} ou no último dia do mês` : `${verb} dia ${day}`;

export const cardDays = (closingDay: number, dueDay: number) =>
  `${lastDays("Fecha", closingDay)} · ${lastDays("Vence", dueDay)}`;
