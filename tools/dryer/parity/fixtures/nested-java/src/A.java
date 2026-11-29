class Report {
    int report(int[] items, int tax) {
        class Local {
            int subtotal(int[] entries, int rate) {
                int running = 0;
                for (int entry : entries) {
                    running += entry * rate;
                }
                if (running > 100) {
                    running = running - 5;
                }
                return running + running * rate;
            }
        }
        Runnable show = () -> {
            int cost = 0;
            for (int item : items) {
                cost += item * tax;
            }
        };
        show.run();
        return new Local().subtotal(items, tax);
    }
}
