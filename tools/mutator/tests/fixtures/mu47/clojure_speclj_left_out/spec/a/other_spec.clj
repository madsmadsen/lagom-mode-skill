(ns a.other-spec
  (:require [speclj.core :refer :all]
            [a.foo :as foo]))

(describe "other"
  (it "eq"
    (should (foo/eq 1 1))
    (should-not (foo/eq 1 2))))
