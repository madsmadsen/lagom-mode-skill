def report(items, tax):
    def subtotal(entries, rate):
        running = 0
        for entry in entries:
            running += entry.cost * entry.count
        if running > 100:
            running = running - 5
        final = running + running * rate
        return round(final, 2)

    show = lambda entries, rate: sum(e.cost * e.count for e in entries)
    return subtotal(items, tax) + show(items, tax)
