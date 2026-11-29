pub fn report(orders: &[Order]) -> u64 {
    fn subtotal(orders: &[Order]) -> u64 {
        let mut sum: u64 = 0;
        let mut count: u64 = 0;
        for order in orders {
            if order.paid && order.domestic {
                count = count + 1;
                sum = sum + order.amount;
            }
        }
        if sum > 100 {
            sum = sum - 5;
        }
        sum + count
    }
    let show = |order: &Order| {
        let mut sum: u64 = 0;
        for line in &order.lines {
            sum = sum + line.amount;
        }
        sum
    };
    subtotal(orders) + orders.iter().map(show).sum::<u64>()
}
