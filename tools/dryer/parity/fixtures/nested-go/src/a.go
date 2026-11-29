package report

func Report(items []Item, tax int) int {
	subtotal := func(entries []Item, rate int) int {
		running := 0
		for _, entry := range entries {
			running += entry.Cost * entry.Count
		}
		if running > 100 {
			running = running - 5
		}
		return running + running*rate
	}
	done := make(chan int)
	go func() {
		cost := 0
		for _, item := range items {
			cost += item.Cost * item.Count
		}
		done <- cost
	}()
	return subtotal(items, tax) + <-done
}
