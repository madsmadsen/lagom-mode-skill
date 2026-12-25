(ns a.foo-mutate
  (:require [clojure.test :refer :all]
            [a.foo :as foo]))

(deftest lt-test
  (is (foo/lt 1 2))
  (is (not (foo/lt 1 1))))
