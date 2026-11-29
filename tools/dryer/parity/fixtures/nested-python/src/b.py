def sum_cost(entries, rate):
    running = 0
    for entry in entries:
        running += entry.cost * entry.count
    final = running + running * rate
    return round(final, 2)
