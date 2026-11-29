(ns report.b)

(defn sum-cost [entries rate]
  (let [running (reduce + 0 (map :cost entries))]
    (if (> running 10)
      (* (- running 1) rate)
      (* running rate))))
