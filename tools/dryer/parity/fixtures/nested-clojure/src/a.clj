(ns report.a)

(defn report [items tax]
  (letfn [(subtotal [entries rate]
            (let [running (reduce + 0 (map :cost entries))
                  extra (filter pos? (map :count entries))]
              (if (> running 100)
                (* (- running 5) rate)
                (* running rate))))]
    (let [shown (map (fn [item]
                       (let [cost (reduce + 0 (map :cost (:parts item)))
                             count (reduce + 0 (map :count (:parts item)))]
                         (* cost count)))
                     items)]
      (+ (subtotal items tax) (count shown)))))
