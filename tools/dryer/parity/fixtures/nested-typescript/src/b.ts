export function sumCost(entries: Item[], rate: number): number {
  let running = 0;
  for (const entry of entries) {
    running += entry.cost * entry.count;
  }
  const final = running + running * rate;
  return final;
}
