export function report(items: Item[], tax: number): number {
  const subtotal = (entries: Item[], rate: number): number => {
    let running = 0;
    for (const entry of entries) {
      running += entry.cost * entry.count;
    }
    if (running > 100) {
      running = running - 5;
    }
    return running + running * rate;
  };
  const shown = items.map((item: Item) => {
    let cost = 0;
    for (const part of item.parts) {
      cost += part.cost * part.count;
    }
    return cost;
  });
  return subtotal(items, tax) + shown.length;
}
