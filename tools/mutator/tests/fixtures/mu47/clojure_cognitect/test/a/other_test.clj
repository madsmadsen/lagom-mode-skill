(ns a.other-test
  (:require [clojure.test :refer :all]
            [a.foo :as foo]))

(deftest eq-test
  (is (foo/eq 1 1))
  (is (not (foo/eq 1 2))))
