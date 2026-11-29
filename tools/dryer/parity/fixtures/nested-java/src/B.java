class Totals {
    int sumCost(int[] entries, int rate) {
        int running = 0;
        for (int entry : entries) {
            running += entry * rate;
        }
        int result = running + running * rate;
        return result;
    }
}
