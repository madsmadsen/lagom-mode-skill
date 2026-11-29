package report

func SumCost(entries []Item, rate int) int {
	running := 0
	for _, entry := range entries {
		running += entry.Cost * entry.Count
	}
	final := running + running*rate
	return final
}
